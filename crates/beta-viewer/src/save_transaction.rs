//! In-memory preparation of a restricted multi-region save candidate.
//!
//! This is not a disk transaction or a complete game save. Callers must ensure
//! runtime entities, pending block ticks, and all other unmodelled world state
//! have not changed. Source chunks with any persisted entities are rejected.

use crate::{
    player_inventory_save::{self, InventorySaveError, PlayerSaveState},
    save_compositor::{self, BlockIdEdit, SaveComposeError, SingleChunkSaveRequest},
};
use beta_core::{
    chunk::ChunkData,
    nbt::{self, NamedTag, Tag, TagType},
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
}

impl fmt::Display for TransactionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(s) => f.write_str(s),
            Self::Player(e) => write!(f, "player: {e}"),
            Self::Chunk(e) => write!(f, "chunk: {e}"),
            Self::Nbt(e) => write!(f, "NBT: {e}"),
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
    let level = player_inventory_save::with_level_player_state(level, player)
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
        Tag::List {
            element_type: TagType::Compound,
            values,
        } if values.is_empty() => Ok(()),
        _ => Err(TransactionError::Invalid(
            "chunk Entities is not an empty compound list",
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
}
