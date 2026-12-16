//! In-memory preparation of a restricted multi-region save candidate.
//!
//! This is not a disk transaction or a complete game save. Callers must ensure
//! runtime entities, pending block ticks, and all other unmodelled world state
//! have not changed. The bounded paths reject source chunks with persisted
//! entities; the full SAVE-002 path ([`prepare_full`]) preserves source
//! entities/tile entities opaquely and implements the native quit loop.

use crate::{
    player_inventory_save::{self, InventorySaveError, PlayerSaveState},
    save_compositor::{
        self, BlockIdEdit, FullBlockEdit, FullChunkSaveRequest, NativeSingleChunkSaveRequest,
        SaveComposeError, SingleChunkSaveRequest, compose_full_chunk_save,
        compose_native_chunk_save,
    },
};
use beta_core::{
    chunk::ChunkData,
    nbt::{self, NamedTag, Tag, TagType},
    region::RegionLimits,
    region_edit::{NativeRegionState, NativeRegionTransaction},
    save::{
        LevelMetadataUpdate, NativeChunkSaveState, NativeLevelState, NativePlayerState,
        SaveError as CoreSaveError, compound_field, level_data_fields, native_player_tag,
        native_quit_plan, size_on_disk_with_allocation, with_level_metadata,
    },
    world::LoadedChunk,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

pub struct ChunkChange<'a> {
    pub coords: (i32, i32),
    pub source_nbt: &'a [u8],
    pub old: &'a ChunkData,
    pub new: &'a ChunkData,
    pub height: &'a [u8; 256],
    pub edits: &'a [BlockIdEdit],
    pub timestamp: u32,
}

pub struct RegionChanges<'a> {
    pub region_coords: (i32, i32),
    pub source: &'a [u8],
    pub chunks: &'a [ChunkChange<'a>],
}

#[derive(Debug)]
pub enum TransactionError {
    Invalid(&'static str),
    Player(InventorySaveError),
    Chunk(SaveComposeError),
    Nbt(nbt::NbtError),
    CoreSave(CoreSaveError),
}

impl fmt::Display for TransactionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(s) => f.write_str(s),
            Self::Player(e) => write!(f, "player: {e}"),
            Self::Chunk(e) => write!(f, "chunk: {e}"),
            Self::Nbt(e) => write!(f, "NBT: {e}"),
            Self::CoreSave(e) => write!(f, "core save primitive: {e}"),
        }
    }
}
impl std::error::Error for TransactionError {}

/// All outputs are owned copies; an error produces no partial candidate.
/// Empty region batches, repeated regions/chunks, misplaced chunks and nonempty
/// source entity lists are refused. A candidate contains uncompressed level NBT;
/// no filesystem or compression/publishing operation is performed.
pub struct SaveCandidate {
    pub level: NamedTag,
    pub regions: BTreeMap<(i32, i32), Vec<u8>>,
}

pub fn prepare(
    level: &NamedTag,
    player: &PlayerSaveState,
    regions: &[RegionChanges<'_>],
) -> Result<SaveCandidate, TransactionError> {
    let level = player_inventory_save::with_level_player_state_native(level, player)
        .map_err(TransactionError::Player)?;
    let mut output = BTreeMap::new();
    for batch in regions {
        if batch.chunks.is_empty() {
            return Err(TransactionError::Invalid("empty region batch"));
        }
        if output.contains_key(&batch.region_coords) {
            return Err(TransactionError::Invalid("duplicate region"));
        }
        let mut changed = BTreeSet::new();
        let mut region = batch.source.to_vec();
        for change in batch.chunks {
            let expected_region = (
                change.coords.0.div_euclid(32),
                change.coords.1.div_euclid(32),
            );
            if expected_region != batch.region_coords {
                return Err(TransactionError::Invalid("chunk outside region"));
            }
            if !changed.insert(change.coords) {
                return Err(TransactionError::Invalid("duplicate chunk"));
            }
            require_empty_entities(change.source_nbt)?;
            region = save_compositor::compose_single_chunk_save(SingleChunkSaveRequest {
                source_region: &region,
                chunk_coords: change.coords,
                source_chunk_nbt: change.source_nbt,
                old_chunk: change.old,
                new_chunk: change.new,
                old_height_map: change.height,
                edits: change.edits,
                timestamp: change.timestamp,
            })
            .map_err(TransactionError::Chunk)?
            .region_bytes;
        }
        output.insert(batch.region_coords, region);
    }
    Ok(SaveCandidate {
        level,
        regions: output,
    })
}

/// One strict native chunk change: the loaded source chunk plus its
/// block-ID journal (see `save_compositor::compose_native_chunk_save`).
pub struct NativeChunkChange<'a> {
    pub coords: (i32, i32),
    pub source_nbt: &'a [u8],
    pub loaded: &'a LoadedChunk,
    pub edits: &'a [BlockIdEdit],
    pub timestamp: u32,
}

pub struct NativeRegionChanges<'a> {
    pub region_coords: (i32, i32),
    pub source: &'a [u8],
    pub chunks: &'a [NativeChunkChange<'a>],
}

/// Explicit deterministic level metadata for a player-rewriting native save:
/// `now_ms` becomes `LastPlayed`, and `SizeOnDisk` is the source value plus
/// the total native allocation delta of this save's chunk writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeSaveMetadata {
    pub now_ms: i64,
    pub source_size_on_disk: i64,
}

pub struct PreparedNativeSave {
    pub candidate: SaveCandidate,
    pub allocation_delta_bytes: u64,
}

/// Strict bounded native save preparation used by the viewer save action
/// and by `save_probe`:
///
/// * chunk changes go through `beta_core::save` / `replace_native`, with
///   `LastUpdate` taken from the level `Time`;
/// * with `player = Some(..)` the level is rewritten through the native
///   bounded player writer and stamped with `mx` metadata (`version`,
///   `LastPlayed`, `SizeOnDisk` = source + allocation delta);
/// * with `player = None` (and `metadata = None`) the level root is carried
///   over unchanged, matching a native chunk-only save;
/// * mismatched player/metadata presence, duplicate regions/chunks and
///   misplaced chunks are rejected before any candidate is produced.
pub fn prepare_native(
    level: &NamedTag,
    player: Option<&PlayerSaveState>,
    regions: &[NativeRegionChanges<'_>],
    metadata: Option<NativeSaveMetadata>,
) -> Result<PreparedNativeSave, TransactionError> {
    if player.is_some() != metadata.is_some() {
        return Err(TransactionError::Invalid(
            "player rewrite and level metadata must be supplied together",
        ));
    }
    let has_chunks = regions.iter().any(|batch| !batch.chunks.is_empty());
    let last_update = if has_chunks {
        level_data_long(level, "Time")?
    } else {
        0
    };
    let mut output = BTreeMap::new();
    let mut allocation_delta_bytes: u64 = 0;
    for batch in regions {
        if batch.chunks.is_empty() {
            return Err(TransactionError::Invalid("empty region batch"));
        }
        if output.contains_key(&batch.region_coords) {
            return Err(TransactionError::Invalid("duplicate region"));
        }
        let mut changed = BTreeSet::new();
        let mut region = batch.source.to_vec();
        for change in batch.chunks {
            let expected_region = (
                change.coords.0.div_euclid(32),
                change.coords.1.div_euclid(32),
            );
            if expected_region != batch.region_coords {
                return Err(TransactionError::Invalid("chunk outside region"));
            }
            if !changed.insert(change.coords) {
                return Err(TransactionError::Invalid("duplicate chunk"));
            }
            let composed = compose_native_chunk_save(NativeSingleChunkSaveRequest {
                source_region: &region,
                chunk_coords: change.coords,
                source_chunk_nbt: change.source_nbt,
                loaded_old: change.loaded,
                edits: change.edits,
                last_update,
                timestamp: change.timestamp,
            })
            .map_err(TransactionError::Chunk)?;
            allocation_delta_bytes = allocation_delta_bytes
                .checked_add(composed.allocation_delta_bytes)
                .ok_or(TransactionError::Invalid("allocation delta overflow"))?;
            region = composed.region_bytes;
        }
        output.insert(batch.region_coords, region);
    }

    let level = match (player, metadata) {
        (Some(player), Some(metadata)) => {
            let with_player = player_inventory_save::with_level_player_state_native(level, player)
                .map_err(TransactionError::Player)?;
            let size_on_disk =
                size_on_disk_with_allocation(metadata.source_size_on_disk, allocation_delta_bytes)
                    .map_err(TransactionError::CoreSave)?;
            with_level_metadata(
                &with_player,
                &LevelMetadataUpdate {
                    last_played: Some(metadata.now_ms),
                    size_on_disk: Some(size_on_disk),
                    version: Some(beta_core::save::NATIVE_LEVEL_VERSION),
                },
            )
            .map_err(TransactionError::CoreSave)?
        }
        (None, None) => level.clone(),
        _ => unreachable!("player/metadata pairing checked above"),
    };
    Ok(PreparedNativeSave {
        candidate: SaveCandidate {
            level,
            regions: output,
        },
        allocation_delta_bytes,
    })
}

/// One region source of a full save: existing region bytes, or `None` when
/// the region file is absent and must be created by this save.
pub type FullRegionSource<'a> = ((i32, i32), Option<&'a [u8]>);

/// One loaded chunk of a full SAVE-002 save: its source-loaded state, the
/// live chunk data, the ordered edit journal between them, and the native
/// `lm.a(Z)` save flags the caller observed (`dirty` from the journal,
/// `entity_dirty` from non-empty source entities, `last_save` the level
/// time at load).
pub struct FullChunkWork<'a> {
    pub coords: (i32, i32),
    pub source: &'a LoadedChunk,
    pub live: &'a ChunkData,
    pub edits: &'a [FullBlockEdit],
    pub save_state: NativeChunkSaveState,
}

pub struct PreparedFullSave {
    pub candidate: SaveCandidate,
    /// Total native allocation delta accumulated by this save's chunk
    /// writes, including 8192-byte headers of regions created by this save.
    pub allocation_delta_bytes: u64,
    /// Chunk coordinates actually written, in native local-slot order.
    pub saved_chunks: Vec<(i32, i32)>,
    /// Number of `fd.a(int)` calls the quit loop needed.
    pub quit_calls: usize,
}

/// Prepare a full SAVE-002 native save candidate in memory.
///
/// This replays the real quit path `while (!fd.a(i++)) {}` over the given
/// chunks: `D()` writes `level.dat` first — so the candidate level carries
/// `level.size_on_disk` exactly as supplied (the source value on a first
/// save, source + first delta on a second save without an `ei` reload),
/// stamped with `now_ms` as `LastPlayed` and version 19132 — then
/// `kx.a(false, null)` saves at most two dirty chunks per call in native
/// local-slot order through one multi-region transaction. Chunks whose
/// region source is `None` create that region file (8192-byte header
/// charged to the delta); regions never written keep their source bytes in
/// the candidate. The level is a fresh typed `Data` compound (unknown
/// source fields dropped, `Player` present only when `player` is `Some`),
/// matching native `ei.a(List)`.
pub fn prepare_full(
    level: &NativeLevelState,
    player: Option<&NativePlayerState>,
    chunks: &[FullChunkWork<'_>],
    region_sources: &[FullRegionSource<'_>],
    now_ms: i64,
    timestamp: u32,
) -> Result<PreparedFullSave, TransactionError> {
    let limits = RegionLimits::default();
    let mut sources: BTreeMap<(i32, i32), Option<&[u8]>> = BTreeMap::new();
    for (coords, bytes) in region_sources {
        if sources.insert(*coords, *bytes).is_some() {
            return Err(TransactionError::Invalid("duplicate region source"));
        }
    }
    let mut slots: Vec<Option<NativeChunkSaveState>> = vec![None; 1024];
    let mut by_slot: Vec<Option<&FullChunkWork<'_>>> = vec![None; 1024];
    let mut seen_coords = BTreeSet::new();
    for work in chunks {
        if !seen_coords.insert(work.coords) {
            return Err(TransactionError::Invalid("duplicate chunk"));
        }
        let (cx, cz) = work.coords;
        if (work.source.x, work.source.z) != work.coords {
            return Err(TransactionError::Invalid(
                "source chunk coordinates do not match the work entry",
            ));
        }
        let region = (cx.div_euclid(32), cz.div_euclid(32));
        if !sources.contains_key(&region) {
            return Err(TransactionError::Invalid(
                "chunk region has no declared source",
            ));
        }
        let slot = usize::try_from((cx & 31) + 32 * (cz & 31))
            .map_err(|_| TransactionError::Invalid("chunk slot outside the native table"))?;
        if slots[slot].is_some() {
            return Err(TransactionError::Invalid("chunk slot collision"));
        }
        slots[slot] = Some(work.save_state);
        by_slot[slot] = Some(work);
    }

    let mut transaction = NativeRegionTransaction::new();
    for (coords, bytes) in &sources {
        if let Some(bytes) = bytes {
            let state = NativeRegionState::from_existing(bytes.to_vec(), limits)
                .map_err(SaveComposeError::Region)
                .map_err(TransactionError::Chunk)?;
            transaction.insert(coords.0, coords.1, state);
        }
    }

    let plan = native_quit_plan(&slots, level.time);
    let mut allocation_delta_bytes: u64 = 0;
    let mut saved_chunks = Vec::new();
    for call in &plan {
        for slot in &call.saved {
            let work = by_slot[*slot].expect("planned slot has a work entry");
            let composed = compose_full_chunk_save(FullChunkSaveRequest {
                chunk_coords: work.coords,
                source: work.source,
                live: work.live,
                edits: work.edits,
                last_update: level.time,
            })
            .map_err(TransactionError::Chunk)?;
            let written = transaction
                .save_chunk(
                    work.coords.0,
                    work.coords.1,
                    &composed.chunk_nbt,
                    timestamp,
                    limits,
                )
                .map_err(SaveComposeError::Region)
                .map_err(TransactionError::Chunk)?;
            allocation_delta_bytes = allocation_delta_bytes
                .checked_add(written.allocation_delta_bytes)
                .ok_or(TransactionError::Invalid("allocation delta overflow"))?;
            saved_chunks.push(work.coords);
        }
    }

    let mut regions: BTreeMap<(i32, i32), Vec<u8>> = BTreeMap::new();
    for (coords, source_bytes) in &sources {
        match source_bytes {
            Some(_) => {
                let state = transaction
                    .get(coords.0, coords.1)
                    .ok_or(TransactionError::Invalid("region source lost"))?;
                regions.insert(*coords, state.bytes().to_vec());
            }
            None => {
                if let Some(state) = transaction.get(coords.0, coords.1) {
                    regions.insert(*coords, state.bytes().to_vec());
                }
            }
        }
    }

    let mut written_level = level.clone();
    written_level.version = beta_core::save::NATIVE_LEVEL_VERSION;
    written_level.last_played = now_ms;
    let player_tag = match player {
        Some(player) => Some(native_player_tag(player).map_err(TransactionError::CoreSave)?),
        None => None,
    };
    Ok(PreparedFullSave {
        candidate: SaveCandidate {
            level: written_level.root(player_tag.as_ref()),
            regions,
        },
        allocation_delta_bytes,
        saved_chunks,
        quit_calls: plan.len(),
    })
}

fn level_data_long(root: &NamedTag, name: &'static str) -> Result<i64, TransactionError> {
    let fields = level_data_fields(root).map_err(TransactionError::CoreSave)?;
    match compound_field(fields, name).map_err(TransactionError::CoreSave)? {
        Tag::Long(value) => Ok(*value),
        _ => Err(TransactionError::Invalid(
            "level metadata field is not a Long",
        )),
    }
}

fn require_empty_entities(bytes: &[u8]) -> Result<(), TransactionError> {
    let (root, consumed) =
        nbt::read_named(bytes, nbt::Limits::default()).map_err(TransactionError::Nbt)?;
    if consumed != bytes.len() {
        return Err(TransactionError::Invalid("trailing chunk NBT"));
    }
    let Tag::Compound(root) = root.value else {
        return Err(TransactionError::Invalid("chunk root is not a compound"));
    };
    let level = one(&root, "Level")?;
    let Tag::Compound(level) = level else {
        return Err(TransactionError::Invalid("chunk Level is not a compound"));
    };
    match one(level, "Entities")? {
        // Native writers emit an empty Byte list; older synthetic writers
        // emit an empty Compound list. Both mean empty here.
        Tag::List {
            element_type: TagType::Byte | TagType::Compound,
            values,
        } if values.is_empty() => Ok(()),
        _ => Err(TransactionError::Invalid(
            "chunk Entities is not an empty list",
        )),
    }
}

fn one<'a>(fields: &'a [(String, Tag)], name: &str) -> Result<&'a Tag, TransactionError> {
    let mut found = fields.iter().filter(|(n, _)| n == name);
    let Some((_, value)) = found.next() else {
        return Err(TransactionError::Invalid("required NBT field missing"));
    };
    if found.next().is_some() {
        return Err(TransactionError::Invalid("duplicate NBT field"));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::{
        chunk::BlockData,
        items::Inventory,
        nbt,
        region::{RegionFile, RegionLimits},
        region_edit,
    };

    fn data(
        x: i32,
        z: i32,
        entities: Vec<Tag>,
    ) -> (Vec<u8>, ChunkData, ChunkData, [u8; 256], Vec<BlockIdEdit>) {
        let mut old = ChunkData::new();
        old.set(
            0,
            1,
            0,
            BlockData {
                id: 1,
                ..Default::default()
            },
        )
        .unwrap();
        let mut new = old.clone();
        new.set(
            0,
            1,
            0,
            BlockData {
                id: 3,
                ..Default::default()
            },
        )
        .unwrap();
        let mut height = [0; 256];
        height[0] = 2;
        let (blocks, meta, light, sky) = old.raw_arrays();
        let array = |v: &[u8]| Tag::ByteArray(v.iter().map(|x| *x as i8).collect());
        let root = NamedTag {
            name: String::new(),
            value: Tag::Compound(vec![(
                "Level".into(),
                Tag::Compound(vec![
                    ("xPos".into(), Tag::Int(x)),
                    ("zPos".into(), Tag::Int(z)),
                    ("Blocks".into(), array(blocks)),
                    ("Data".into(), array(meta)),
                    ("BlockLight".into(), array(light)),
                    ("SkyLight".into(), array(sky)),
                    ("HeightMap".into(), array(&height)),
                    (
                        "TileEntities".into(),
                        Tag::List {
                            element_type: TagType::Compound,
                            values: vec![],
                        },
                    ),
                    (
                        "Entities".into(),
                        Tag::List {
                            element_type: TagType::Compound,
                            values: entities,
                        },
                    ),
                ]),
            )]),
        };
        (
            nbt::write_named(&root, nbt::Limits::default()).unwrap(),
            old,
            new,
            height,
            vec![BlockIdEdit {
                x: 0,
                y: 1,
                z: 0,
                old_id: 1,
                new_id: 3,
            }],
        )
    }
    fn player() -> PlayerSaveState {
        PlayerSaveState {
            position: [1.0, 2.0, 3.0],
            health: 20,
            air: 300,
            fire: 0,
            inventory: Inventory::new(),
        }
    }
    fn level() -> NamedTag {
        NamedTag {
            name: String::new(),
            value: Tag::Compound(vec![(
                "Data".into(),
                Tag::Compound(vec![
                    ("Player".into(), Tag::Compound(vec![])),
                    ("Future".into(), Tag::Int(42)),
                ]),
            )]),
        }
    }

    #[test]
    fn batches_two_chunks_without_mutating_input_and_keeps_player_extensions() {
        let (a, old_a, new_a, height_a, edits_a) = data(-1, 1, vec![]);
        let (b, old_b, new_b, height_b, edits_b) = data(-2, 1, vec![]);
        let limits = RegionLimits::default();
        let region = region_edit::replace_local(&vec![0; 8192], 31, 1, &a, 1, limits).unwrap();
        let region = region_edit::replace_local(&region, 30, 1, &b, 2, limits).unwrap();
        let original = region.clone();
        let changes = [
            ChunkChange {
                coords: (-1, 1),
                source_nbt: &a,
                old: &old_a,
                new: &new_a,
                height: &height_a,
                edits: &edits_a,
                timestamp: 10,
            },
            ChunkChange {
                coords: (-2, 1),
                source_nbt: &b,
                old: &old_b,
                new: &new_b,
                height: &height_b,
                edits: &edits_b,
                timestamp: 11,
            },
        ];
        let source_level = level();
        let result = prepare(
            &source_level,
            &player(),
            &[RegionChanges {
                region_coords: (-1, 0),
                source: &region,
                chunks: &changes,
            }],
        )
        .unwrap();
        assert_eq!(region, original);
        let loaded = RegionFile::open(&result.regions[&(-1, 0)], limits).unwrap();
        assert_eq!(loaded.read_local(31, 1).unwrap().unwrap().timestamp, 10);
        assert_eq!(loaded.read_local(30, 1).unwrap().unwrap().timestamp, 11);
        let Tag::Compound(root) = &result.level.value else {
            panic!()
        };
        let Tag::Compound(data) = one(root, "Data").unwrap() else {
            panic!()
        };
        assert_eq!(one(data, "Future").unwrap(), &Tag::Int(42));
        assert_eq!(source_level, level());
    }

    #[test]
    fn rejects_entity_data_duplicate_coordinates_and_wrong_region() {
        let (nbt, old, new, height, edits) = data(0, 0, vec![Tag::Compound(vec![])]);
        let region =
            region_edit::replace_local(&vec![0; 8192], 0, 0, &nbt, 1, RegionLimits::default())
                .unwrap();
        let change = ChunkChange {
            coords: (0, 0),
            source_nbt: &nbt,
            old: &old,
            new: &new,
            height: &height,
            edits: &edits,
            timestamp: 1,
        };
        let batches = [RegionChanges {
            region_coords: (0, 0),
            source: &region,
            chunks: std::slice::from_ref(&change),
        }];
        assert!(matches!(
            prepare(&level(), &player(), &batches),
            Err(TransactionError::Invalid(_))
        ));
        let (nbt2, old2, new2, height2, edits2) = data(0, 0, vec![]);
        let region2 =
            region_edit::replace_local(&vec![0; 8192], 0, 0, &nbt2, 1, RegionLimits::default())
                .unwrap();
        let make = || ChunkChange {
            coords: (0, 0),
            source_nbt: &nbt2,
            old: &old2,
            new: &new2,
            height: &height2,
            edits: &edits2,
            timestamp: 1,
        };
        let dup = [make(), make()];
        assert!(matches!(
            prepare(
                &level(),
                &player(),
                &[RegionChanges {
                    region_coords: (0, 0),
                    source: &region2,
                    chunks: &dup
                }]
            ),
            Err(TransactionError::Invalid("duplicate chunk"))
        ));
        assert!(matches!(
            prepare(
                &level(),
                &player(),
                &[RegionChanges {
                    region_coords: (-1, 0),
                    source: &region2,
                    chunks: std::slice::from_ref(&make())
                }]
            ),
            Err(TransactionError::Invalid("chunk outside region"))
        ));
    }

    fn native_level() -> NamedTag {
        NamedTag {
            name: String::new(),
            value: Tag::Compound(vec![(
                "Data".into(),
                Tag::Compound(vec![
                    ("Time".into(), Tag::Long(1437)),
                    ("LastPlayed".into(), Tag::Long(111)),
                    ("SizeOnDisk".into(), Tag::Long(3407872)),
                    ("version".into(), Tag::Int(19132)),
                    (
                        "Player".into(),
                        Tag::Compound(vec![
                            (
                                "Pos".into(),
                                Tag::List {
                                    element_type: TagType::Double,
                                    values: vec![
                                        Tag::Double(0.0),
                                        Tag::Double(1.0),
                                        Tag::Double(2.0),
                                    ],
                                },
                            ),
                            ("Health".into(), Tag::Short(20)),
                            ("Air".into(), Tag::Short(300)),
                            ("Fire".into(), Tag::Short(0)),
                            ("Score".into(), Tag::Int(99)),
                            (
                                "Inventory".into(),
                                Tag::List {
                                    element_type: TagType::Byte,
                                    values: vec![],
                                },
                            ),
                        ]),
                    ),
                ]),
            )]),
        }
    }

    fn data_field<'a>(level: &'a NamedTag, name: &str) -> &'a Tag {
        let Tag::Compound(root) = &level.value else {
            panic!("root")
        };
        let Tag::Compound(data) = one(root, "Data").unwrap() else {
            panic!("Data")
        };
        one(data, name).unwrap()
    }

    #[test]
    fn prepare_native_player_and_chunk_applies_metadata_and_drops_score() {
        let (nbt_bytes, _old, _new, _height, edits) = data(0, 0, vec![]);
        let region = region_edit::replace_local(
            &vec![0; 8192],
            0,
            0,
            &nbt_bytes,
            1,
            RegionLimits::default(),
        )
        .unwrap();
        let record = RegionFile::open(&region, RegionLimits::default())
            .unwrap()
            .read_local(0, 0)
            .unwrap()
            .unwrap();
        let loaded =
            beta_core::world::load_chunk_nbt(record.nbt, (0, 0), nbt::Limits::default()).unwrap();
        let change = NativeChunkChange {
            coords: (0, 0),
            source_nbt: &nbt_bytes,
            loaded: &loaded,
            edits: &edits,
            timestamp: 9,
        };
        let batches = [NativeRegionChanges {
            region_coords: (0, 0),
            source: &region,
            chunks: std::slice::from_ref(&change),
        }];
        let source_level = native_level();
        let prepared = prepare_native(
            &source_level,
            Some(&player()),
            &batches,
            Some(NativeSaveMetadata {
                now_ms: 222,
                source_size_on_disk: 3407872,
            }),
        )
        .unwrap();
        let Tag::Long(written_size) = data_field(&prepared.candidate.level, "SizeOnDisk") else {
            panic!("SizeOnDisk long")
        };
        assert_eq!(
            *written_size,
            3407872 + i64::try_from(prepared.allocation_delta_bytes).unwrap()
        );
        assert_eq!(
            data_field(&prepared.candidate.level, "LastPlayed"),
            &Tag::Long(222)
        );
        assert_eq!(
            data_field(&prepared.candidate.level, "version"),
            &Tag::Int(19132)
        );
        let Tag::Compound(player_fields) = data_field(&prepared.candidate.level, "Player") else {
            panic!("Player")
        };
        assert!(!player_fields.iter().any(|(name, _)| name == "Score"));
        assert_eq!(one(player_fields, "Health").unwrap(), &Tag::Short(20));
        let out_region = &prepared.candidate.regions[&(0, 0)];
        let slot = RegionFile::open(out_region, RegionLimits::default())
            .unwrap()
            .read_local(0, 0)
            .unwrap()
            .unwrap();
        let reloaded =
            beta_core::world::load_chunk_nbt(slot.nbt, (0, 0), nbt::Limits::default()).unwrap();
        assert_eq!(reloaded.data.get(0, 1, 0).unwrap().id, 3);
        assert_eq!(reloaded.last_update, 1437);
        assert_eq!(source_level, native_level());
    }

    #[test]
    fn prepare_native_block_only_leaves_level_unchanged_and_requires_metadata_pairing() {
        let (nbt_bytes, _old, _new, _height, edits) = data(0, 0, vec![]);
        let region = region_edit::replace_local(
            &vec![0; 8192],
            0,
            0,
            &nbt_bytes,
            1,
            RegionLimits::default(),
        )
        .unwrap();
        let record = RegionFile::open(&region, RegionLimits::default())
            .unwrap()
            .read_local(0, 0)
            .unwrap()
            .unwrap();
        let loaded =
            beta_core::world::load_chunk_nbt(record.nbt, (0, 0), nbt::Limits::default()).unwrap();
        let change = NativeChunkChange {
            coords: (0, 0),
            source_nbt: &nbt_bytes,
            loaded: &loaded,
            edits: &edits,
            timestamp: 9,
        };
        let batches = [NativeRegionChanges {
            region_coords: (0, 0),
            source: &region,
            chunks: std::slice::from_ref(&change),
        }];
        let source_level = native_level();
        let prepared = prepare_native(&source_level, None, &batches, None).unwrap();
        assert_eq!(prepared.candidate.level, source_level);
        assert!(matches!(
            prepare_native(&source_level, Some(&player()), &batches, None,),
            Err(TransactionError::Invalid(_))
        ));
        assert!(matches!(
            prepare_native(
                &source_level,
                None,
                &batches,
                Some(NativeSaveMetadata {
                    now_ms: 1,
                    source_size_on_disk: 1,
                }),
            ),
            Err(TransactionError::Invalid(_))
        ));
    }

    fn full_loaded(
        coords: (i32, i32),
        chunk: &ChunkData,
        height: &[u8; 256],
        entities: Vec<Tag>,
    ) -> beta_core::world::LoadedChunk {
        let state = beta_core::save::NativeChunkState {
            x: coords.0,
            z: coords.1,
            last_update: 99,
            terrain_populated: true,
            data: chunk,
            height_map: height,
            entities: &entities,
            tile_entities: &[],
        };
        let nbt = beta_core::save::native_chunk_nbt(&state).unwrap();
        beta_core::world::load_chunk_nbt(nbt, coords, nbt::Limits::default()).unwrap()
    }

    fn stone_chunk() -> (ChunkData, [u8; 256]) {
        let mut chunk = ChunkData::new();
        chunk
            .set(
                3,
                10,
                4,
                BlockData {
                    id: 1,
                    ..Default::default()
                },
            )
            .unwrap();
        let mut height = [0_u8; 256];
        height[(4 << 4) | 3] = 11;
        (chunk, height)
    }

    fn full_level_state() -> NativeLevelState {
        NativeLevelState {
            random_seed: 42,
            spawn: [0, 64, 0],
            time: 1437,
            size_on_disk: 3407872,
            last_played: 111,
            level_name: "Synthetic".into(),
            version: 19132,
            rain_time: 0,
            raining: false,
            thunder_time: 0,
            thundering: false,
        }
    }

    fn full_work<'a>(
        coords: (i32, i32),
        source: &'a LoadedChunk,
        live: &'a ChunkData,
        edits: &'a [FullBlockEdit],
        dirty: bool,
    ) -> FullChunkWork<'a> {
        FullChunkWork {
            coords,
            source,
            live,
            edits,
            save_state: NativeChunkSaveState {
                dirty,
                entity_dirty: !source.entities.is_empty(),
                last_save: 1437,
                save_disabled: false,
            },
        }
    }

    #[test]
    fn prepare_full_quit_loop_slot_order_new_region_and_first_save_size() {
        let (chunk_a, height_a) = stone_chunk();
        let (chunk_b, height_b) = stone_chunk();
        let (chunk_c, height_c) = stone_chunk();
        let entity = Tag::Compound(vec![("id".into(), Tag::String("Sheep".into()))]);
        let loaded_a = full_loaded((0, 0), &chunk_a, &height_a, vec![entity.clone()]);
        let loaded_b = full_loaded((1, 0), &chunk_b, &height_b, vec![]);
        let loaded_c = full_loaded((32, 1), &chunk_c, &height_c, vec![]);
        let region_limits = RegionLimits::default();
        let region00 = region_edit::replace_native(
            &vec![0_u8; 8192],
            0,
            0,
            &loaded_a.raw_nbt,
            5,
            region_limits,
        )
        .unwrap()
        .bytes;
        let region00 =
            region_edit::replace_native(&region00, 1, 0, &loaded_b.raw_nbt, 6, region_limits)
                .unwrap()
                .bytes;
        let edit = [FullBlockEdit {
            x: 3,
            y: 10,
            z: 4,
            old_id: 1,
            new_id: 3,
            old_meta: 0,
            new_meta: 0,
        }];
        let mut live_a = chunk_a.clone();
        live_a
            .set(
                3,
                10,
                4,
                BlockData {
                    id: 3,
                    ..Default::default()
                },
            )
            .unwrap();
        let mut live_b = chunk_b.clone();
        live_b
            .set(
                3,
                10,
                4,
                BlockData {
                    id: 3,
                    ..Default::default()
                },
            )
            .unwrap();
        let mut live_c = chunk_c.clone();
        live_c
            .set(
                3,
                10,
                4,
                BlockData {
                    id: 3,
                    ..Default::default()
                },
            )
            .unwrap();
        let works = [
            full_work((0, 0), &loaded_a, &live_a, &edit, true),
            full_work((1, 0), &loaded_b, &live_b, &edit, true),
            full_work((32, 1), &loaded_c, &live_c, &edit, true),
        ];
        let sources: [FullRegionSource<'_>; 2] = [((0, 0), Some(&region00[..])), ((1, 0), None)];
        let prepared = prepare_full(&full_level_state(), None, &works, &sources, 222, 42).unwrap();
        // Slot order: (0,0)=0, (1,0)=1, (32,1)=32; two chunks per call.
        assert_eq!(prepared.saved_chunks, vec![(0, 0), (1, 0), (32, 1)]);
        assert_eq!(prepared.quit_calls, 2);
        // First save writes the source SizeOnDisk (D() before chunks) and no
        // Player field when the player list is empty.
        assert_eq!(
            data_field(&prepared.candidate.level, "SizeOnDisk"),
            &Tag::Long(3407872)
        );
        assert_eq!(
            data_field(&prepared.candidate.level, "LastPlayed"),
            &Tag::Long(222)
        );
        let data_fields = level_data_fields(&prepared.candidate.level).unwrap();
        assert!(!data_fields.iter().any(|(name, _)| name == "Player"));
        // New region (1,0) was created: header 8192 + one sector charged.
        assert!(prepared.allocation_delta_bytes >= 8192 + 4096);
        let new_region = &prepared.candidate.regions[&(1, 0)];
        assert!(new_region.len() >= 8192 + 4096);
        let record = RegionFile::open(new_region, region_limits)
            .unwrap()
            .read_local(0, 1)
            .unwrap()
            .unwrap();
        let reloaded =
            beta_core::world::load_chunk_nbt(record.nbt, (32, 1), nbt::Limits::default()).unwrap();
        assert_eq!(reloaded.data.get(3, 10, 4).unwrap().id, 3);
        // Entity preservation in region (0,0).
        let record_a = RegionFile::open(&prepared.candidate.regions[&(0, 0)], region_limits)
            .unwrap()
            .read_local(0, 0)
            .unwrap()
            .unwrap();
        let reloaded_a =
            beta_core::world::load_chunk_nbt(record_a.nbt, (0, 0), nbt::Limits::default()).unwrap();
        assert_eq!(reloaded_a.entities, vec![entity]);
        assert_eq!(reloaded_a.last_update, 1437);

        // Second-save policy: a level state preset to source + first delta
        // is written verbatim, without re-reading any ei.
        let mut second_level = full_level_state();
        second_level.size_on_disk =
            3407872 + i64::try_from(prepared.allocation_delta_bytes).unwrap();
        let prepared2 = prepare_full(&second_level, None, &works[..1], &sources, 333, 43).unwrap();
        assert_eq!(
            data_field(&prepared2.candidate.level, "SizeOnDisk"),
            &Tag::Long(second_level.size_on_disk)
        );
    }

    #[test]
    fn prepare_full_no_dirty_chunks_saves_nothing_and_rejects_bad_sources() {
        let (chunk_a, height_a) = stone_chunk();
        let loaded_a = full_loaded((0, 0), &chunk_a, &height_a, vec![]);
        let works = [full_work((0, 0), &loaded_a, &chunk_a, &[], false)];
        let region00 = region_edit::replace_native(
            &vec![0_u8; 8192],
            0,
            0,
            &loaded_a.raw_nbt,
            5,
            RegionLimits::default(),
        )
        .unwrap()
        .bytes;
        let sources: [FullRegionSource<'_>; 1] = [((0, 0), Some(&region00[..]))];
        let prepared = prepare_full(&full_level_state(), None, &works, &sources, 222, 42).unwrap();
        assert!(prepared.saved_chunks.is_empty());
        assert_eq!(prepared.allocation_delta_bytes, 0);
        assert_eq!(prepared.quit_calls, 1);
        assert_eq!(prepared.candidate.regions[&(0, 0)], region00);

        // Missing region source declaration is rejected.
        assert!(prepare_full(&full_level_state(), None, &works, &[], 222, 42).is_err());
        // Duplicate region source is rejected.
        let dup: [FullRegionSource<'_>; 2] =
            [((0, 0), Some(&region00[..])), ((0, 0), Some(&region00[..]))];
        assert!(prepare_full(&full_level_state(), None, &works, &dup, 222, 42).is_err());
    }
}
