//! Conservative in-memory composition of one edited Beta chunk into McRegion bytes.
//!
//! This deliberately supports only a small allowlist of block IDs in a
//! no-tile-entity chunk. It does not touch the filesystem, level.dat, player
//! state, lighting, entities, or the viewer's live world. In particular, the
//! source entity list is retained even if runtime entities have changed. This is an in-memory
//! adapter with fixture/unit coverage; it is not a complete or native-validated
//! Minecraft world-save implementation.

use beta_core::{
    chunk::{BLOCKS_LEN, ChunkData, NIBBLES_LEN},
    chunk_edit::{self, ChunkEditError},
    height_map::{self, HeightMapError},
    light::{emission_level, opacity_level},
    nbt::{self, NamedTag, Tag, TagType},
    region::{self, RegionError, RegionFile, RegionLimits},
    region_edit,
};
use std::{collections::HashSet, error::Error, fmt};

const SAFE_CHUNK_IDS: &[u8] = &[
    0, 1, 2, 3, 4, 5, 7, 12, 13, 14, 15, 16, 17, 18, 20, 24, 35, 43, 44, 45, 48, 49,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockIdEdit {
    pub x: u8,
    pub y: u8,
    pub z: u8,
    pub old_id: u8,
    pub new_id: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveComposeError {
    Invalid(&'static str),
    Nbt(nbt::NbtError),
    Chunk(ChunkEditError),
    HeightMap(HeightMapError),
    Region(RegionError),
}

impl fmt::Display for SaveComposeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(reason) => f.write_str(reason),
            Self::Nbt(error) => write!(f, "NBT: {error}"),
            Self::Chunk(error) => write!(f, "chunk edit: {error}"),
            Self::HeightMap(error) => write!(f, "height map: {error}"),
            Self::Region(error) => write!(f, "region: {error}"),
        }
    }
}

impl Error for SaveComposeError {}

impl From<nbt::NbtError> for SaveComposeError {
    fn from(value: nbt::NbtError) -> Self {
        Self::Nbt(value)
    }
}

impl From<ChunkEditError> for SaveComposeError {
    fn from(value: ChunkEditError) -> Self {
        Self::Chunk(value)
    }
}

impl From<HeightMapError> for SaveComposeError {
    fn from(value: HeightMapError) -> Self {
        Self::HeightMap(value)
    }
}

impl From<RegionError> for SaveComposeError {
    fn from(value: RegionError) -> Self {
        Self::Region(value)
    }
}

pub struct SingleChunkSaveRequest<'a> {
    /// Existing complete McRegion bytes containing `chunk_nbt` at `chunk_coords`.
    pub source_region: &'a [u8],
    pub chunk_coords: (i32, i32),
    /// Exact uncompressed NBT payload currently stored in the region slot.
    pub source_chunk_nbt: &'a [u8],
    pub old_chunk: &'a ChunkData,
    pub new_chunk: &'a ChunkData,
    /// Native unsigned byte values, in `(z << 4) | x` order.
    pub old_height_map: &'a [u8; 256],
    /// Ordered block ID journal. Each coordinate may appear at most once and
    /// its `old_id` must match the source chunk.
    pub edits: &'a [BlockIdEdit],
    pub timestamp: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposedChunkSave {
    pub region_bytes: Vec<u8>,
    pub chunk_nbt: Vec<u8>,
    pub height_map: [u8; 256],
}

/// Validate and compose one edited chunk entirely in memory.
///
/// The source NBT, typed old chunk, and old height map must agree exactly. The
/// chunk must carry an explicit empty `TileEntities` compound list. Every block
/// ID in both old and new arrays, and every journal ID, must belong to
/// `SAFE_CHUNK_IDS`; all other IDs are rejected. This allowlist is a conservative
/// implementation restriction, not evidence of native save parity. Each transition must preserve
/// native opacity and emission, leaving the source light arrays valid.
/// The native height-map
/// transition is replayed in the supplied order before the edited NBT is put
/// into a copied region buffer. Other region slots and unknown NBT tags are
/// retained. Any failed check returns without changing caller-owned inputs.
pub fn compose_single_chunk_save(
    request: SingleChunkSaveRequest<'_>,
) -> Result<ComposedChunkSave, SaveComposeError> {
    let limits = RegionLimits::default();
    let (chunk_x, chunk_z) = request.chunk_coords;
    let local_x = region::local_coord(chunk_x);
    let local_z = region::local_coord(chunk_z);
    let source_region = RegionFile::open(request.source_region, limits)?;
    let source_record =
        source_region
            .read_local(local_x, local_z)?
            .ok_or(SaveComposeError::Invalid(
                "source chunk region slot is empty",
            ))?;
    if source_record.nbt != request.source_chunk_nbt {
        return Err(SaveComposeError::Invalid(
            "source NBT does not match the requested region slot",
        ));
    }

    let (source_root, consumed) =
        nbt::read_named(request.source_chunk_nbt, nbt::Limits::default())?;
    if consumed != request.source_chunk_nbt.len() {
        return Err(SaveComposeError::Invalid("source NBT has trailing bytes"));
    }
    let level_index = unique_field(root_fields(&source_root)?, "Level")?
        .ok_or(SaveComposeError::Invalid("chunk Level is missing"))?;
    let Tag::Compound(level_fields) = &root_fields(&source_root)?[level_index].1 else {
        return Err(SaveComposeError::Invalid("chunk Level is not a compound"));
    };
    let x_index = unique_field(level_fields, "xPos")?
        .ok_or(SaveComposeError::Invalid("chunk xPos is missing"))?;
    let z_index = unique_field(level_fields, "zPos")?
        .ok_or(SaveComposeError::Invalid("chunk zPos is missing"))?;
    if !matches!(level_fields[x_index].1, Tag::Int(value) if value == chunk_x)
        || !matches!(level_fields[z_index].1, Tag::Int(value) if value == chunk_z)
    {
        return Err(SaveComposeError::Invalid(
            "source chunk coordinates do not match the region slot",
        ));
    }

    require_empty_tile_entities(level_fields)?;
    let source_blocks = byte_array(level_fields, "Blocks", BLOCKS_LEN)?;
    let source_data = byte_array(level_fields, "Data", NIBBLES_LEN)?;
    let source_block_light = byte_array(level_fields, "BlockLight", NIBBLES_LEN)?;
    let source_sky_light = byte_array(level_fields, "SkyLight", NIBBLES_LEN)?;
    let source_height = byte_array(level_fields, "HeightMap", 256)?;
    let old_height: [u8; 256] = *request.old_height_map;
    if source_height != old_height {
        return Err(SaveComposeError::Invalid(
            "old HeightMap does not match source NBT",
        ));
    }

    let (old_blocks, old_data, old_block_light, old_sky_light) = request.old_chunk.raw_arrays();
    let (new_blocks, new_data, new_block_light, new_sky_light) = request.new_chunk.raw_arrays();
    if source_blocks != old_blocks
        || source_data != old_data
        || source_block_light != old_block_light
        || source_sky_light != old_sky_light
    {
        return Err(SaveComposeError::Invalid(
            "typed old chunk does not match source NBT arrays",
        ));
    }
    if old_data != new_data || old_block_light != new_block_light || old_sky_light != new_sky_light
    {
        return Err(SaveComposeError::Invalid(
            "this save path supports block ID edits only; metadata and light must be unchanged",
        ));
    }
    if request.edits.is_empty() {
        return Err(SaveComposeError::Invalid("edit journal is empty"));
    }
    if old_blocks
        .iter()
        .chain(new_blocks)
        .any(|id| !SAFE_CHUNK_IDS.contains(id))
    {
        return Err(SaveComposeError::Invalid(
            "chunk contains a block ID outside the confirmed safe set",
        ));
    }

    let mut replayed_blocks = old_blocks.to_vec();
    let mut replayed_height = old_height;
    let opacity = std::array::from_fn(|id| opacity_level(id as u8));
    let mut edited_cells = HashSet::with_capacity(request.edits.len());
    for edit in request.edits {
        if !SAFE_CHUNK_IDS.contains(&edit.old_id) || !SAFE_CHUNK_IDS.contains(&edit.new_id) {
            return Err(SaveComposeError::Invalid(
                "edit uses a block ID outside the confirmed safe set",
            ));
        }
        if edit.old_id == edit.new_id {
            return Err(SaveComposeError::Invalid("edit does not change block ID"));
        }
        if opacity_level(edit.old_id) != opacity_level(edit.new_id)
            || emission_level(edit.old_id) != emission_level(edit.new_id)
        {
            return Err(SaveComposeError::Invalid(
                "edit changes native opacity or emission and needs light reconciliation",
            ));
        }
        let index = beta_core::chunk::block_index(edit.x, edit.y, edit.z)
            .map_err(|_| SaveComposeError::Invalid("edit coordinate is outside the chunk"))?;
        if !edited_cells.insert((edit.x, edit.y, edit.z)) {
            return Err(SaveComposeError::Invalid(
                "edit journal contains a duplicate coordinate",
            ));
        }
        if replayed_blocks[index] != edit.old_id {
            return Err(SaveComposeError::Invalid(
                "edit journal old ID does not match ordered prior state",
            ));
        }
        replayed_blocks[index] = edit.new_id;
        let height_index = (usize::from(edit.z) << 4) | usize::from(edit.x);
        replayed_height[height_index] = height_map::height_after_block_edit(
            &replayed_blocks,
            usize::from(edit.x),
            usize::from(edit.y),
            usize::from(edit.z),
            edit.new_id,
            replayed_height[height_index],
            &opacity,
        )?;
    }
    if replayed_blocks != new_blocks {
        return Err(SaveComposeError::Invalid(
            "edit journal does not reproduce the complete new Blocks array",
        ));
    }

    let old_scan = scan_height_map(old_blocks);
    if old_scan != old_height {
        return Err(SaveComposeError::Invalid(
            "source HeightMap is inconsistent with source Blocks",
        ));
    }
    if scan_height_map(new_blocks) != replayed_height {
        return Err(SaveComposeError::Invalid(
            "native incremental HeightMap differs from final block columns",
        ));
    }

    let mut updated_root = chunk_edit::with_chunk_data(&source_root, request.new_chunk)?;
    let Tag::Compound(updated_root_fields) = &mut updated_root.value else {
        return Err(SaveComposeError::Invalid("chunk root is not a compound"));
    };
    let updated_level_index = unique_field(updated_root_fields, "Level")?
        .ok_or(SaveComposeError::Invalid("updated chunk Level is missing"))?;
    let Tag::Compound(updated_level_fields) = &mut updated_root_fields[updated_level_index].1
    else {
        return Err(SaveComposeError::Invalid(
            "updated chunk Level is not a compound",
        ));
    };
    let height_index = unique_field(updated_level_fields, "HeightMap")?
        .ok_or(SaveComposeError::Invalid("updated HeightMap is missing"))?;
    updated_level_fields[height_index].1 =
        Tag::ByteArray(replayed_height.map(|v| v as i8).to_vec());

    let chunk_nbt = nbt::write_named(&updated_root, nbt::Limits::default())?;
    let (round_trip, encoded_len) = nbt::read_named(&chunk_nbt, nbt::Limits::default())?;
    if encoded_len != chunk_nbt.len() || round_trip != updated_root {
        return Err(SaveComposeError::Invalid(
            "updated chunk NBT failed round trip",
        ));
    }

    let region_bytes = region_edit::replace_local(
        request.source_region,
        local_x,
        local_z,
        &chunk_nbt,
        request.timestamp,
        limits,
    )?;
    verify_region_slots_unchanged(
        request.source_region,
        &region_bytes,
        (local_x, local_z),
        &chunk_nbt,
        request.timestamp,
        limits,
    )?;
    Ok(ComposedChunkSave {
        region_bytes,
        chunk_nbt,
        height_map: replayed_height,
    })
}

fn root_fields(root: &NamedTag) -> Result<&[(String, Tag)], SaveComposeError> {
    match &root.value {
        Tag::Compound(fields) => Ok(fields),
        _ => Err(SaveComposeError::Invalid("chunk root is not a compound")),
    }
}

fn unique_field(
    fields: &[(String, Tag)],
    name: &'static str,
) -> Result<Option<usize>, SaveComposeError> {
    let mut found = None;
    for (index, (key, _)) in fields.iter().enumerate() {
        if key == name && found.replace(index).is_some() {
            return Err(SaveComposeError::Invalid(
                "NBT path contains a duplicate field",
            ));
        }
    }
    Ok(found)
}

fn byte_array(
    fields: &[(String, Tag)],
    name: &'static str,
    expected: usize,
) -> Result<Vec<u8>, SaveComposeError> {
    let index = unique_field(fields, name)?
        .ok_or(SaveComposeError::Invalid("required array is missing"))?;
    let Tag::ByteArray(values) = &fields[index].1 else {
        return Err(SaveComposeError::Invalid(
            "required array has the wrong NBT type",
        ));
    };
    if values.len() != expected {
        return Err(SaveComposeError::Invalid(
            "required array has the wrong length",
        ));
    }
    Ok(values.iter().map(|value| *value as u8).collect())
}

fn require_empty_tile_entities(fields: &[(String, Tag)]) -> Result<(), SaveComposeError> {
    let index = unique_field(fields, "TileEntities")?.ok_or(SaveComposeError::Invalid(
        "TileEntities list is required for this save path",
    ))?;
    match &fields[index].1 {
        Tag::List {
            element_type: TagType::Compound,
            values,
        } if values.is_empty() => Ok(()),
        Tag::List { values, .. } if !values.is_empty() => Err(SaveComposeError::Invalid(
            "chunk contains unhandled tile entities",
        )),
        _ => Err(SaveComposeError::Invalid(
            "TileEntities must be an explicit empty compound list",
        )),
    }
}

fn scan_height_map(blocks: &[u8]) -> [u8; 256] {
    let mut heights = [0; 256];
    for x in 0..16 {
        for z in 0..16 {
            for y in (0..128).rev() {
                let index = (x << 11) | (z << 7) | y;
                if opacity_level(blocks[index]) != 0 {
                    heights[(z << 4) | x] = (y + 1) as u8;
                    break;
                }
            }
        }
    }
    heights
}

fn verify_region_slots_unchanged(
    source: &[u8],
    output: &[u8],
    target: (u8, u8),
    chunk_nbt: &[u8],
    timestamp: u32,
    limits: RegionLimits,
) -> Result<(), SaveComposeError> {
    let before = RegionFile::open(source, limits)?;
    let after = RegionFile::open(output, limits)?;
    for z in 0..32 {
        for x in 0..32 {
            let previous = before.read_local(x, z)?;
            let current = after.read_local(x, z)?;
            if (x, z) == target {
                if current.is_none_or(|record| {
                    record.nbt != chunk_nbt
                        || record.timestamp != timestamp
                        || record.compression != 2
                }) {
                    return Err(SaveComposeError::Invalid(
                        "updated region target did not round trip",
                    ));
                }
            } else if previous != current {
                return Err(SaveComposeError::Invalid(
                    "composing chunk changed a neighboring region slot",
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::chunk::BlockData;

    fn chunk_root(coords: (i32, i32), chunk: &ChunkData, height: &[u8; 256]) -> NamedTag {
        let (blocks, data, block_light, sky_light) = chunk.raw_arrays();
        NamedTag {
            name: "".into(),
            value: Tag::Compound(vec![(
                "Level".into(),
                Tag::Compound(vec![
                    ("xPos".into(), Tag::Int(coords.0)),
                    ("zPos".into(), Tag::Int(coords.1)),
                    (
                        "Blocks".into(),
                        Tag::ByteArray(blocks.iter().map(|v| *v as i8).collect()),
                    ),
                    (
                        "Data".into(),
                        Tag::ByteArray(data.iter().map(|v| *v as i8).collect()),
                    ),
                    (
                        "BlockLight".into(),
                        Tag::ByteArray(block_light.iter().map(|v| *v as i8).collect()),
                    ),
                    (
                        "SkyLight".into(),
                        Tag::ByteArray(sky_light.iter().map(|v| *v as i8).collect()),
                    ),
                    (
                        "HeightMap".into(),
                        Tag::ByteArray(height.iter().map(|v| *v as i8).collect()),
                    ),
                    (
                        "TileEntities".into(),
                        Tag::List {
                            element_type: TagType::Compound,
                            values: vec![],
                        },
                    ),
                    ("FutureTag".into(), Tag::Long(0x1234_5678)),
                ]),
            )]),
        }
    }

    fn setup() -> (
        Vec<u8>,
        Vec<u8>,
        ChunkData,
        ChunkData,
        [u8; 256],
        Vec<BlockIdEdit>,
    ) {
        let coords = (-1, 2);
        let mut old = ChunkData::new();
        old.set(
            3,
            10,
            4,
            BlockData {
                id: 1,
                ..Default::default()
            },
        )
        .unwrap();
        let mut new = old.clone();
        new.set(
            3,
            10,
            4,
            BlockData {
                id: 3,
                ..Default::default()
            },
        )
        .unwrap();
        let mut height = [0; 256];
        height[(4 << 4) | 3] = 11;
        let source_nbt =
            nbt::write_named(&chunk_root(coords, &old, &height), nbt::Limits::default()).unwrap();
        let neighbor_nbt = nbt::write_named(
            &chunk_root((-2, 2), &ChunkData::new(), &[0; 256]),
            nbt::Limits::default(),
        )
        .unwrap();
        let region_with_neighbor = region_edit::replace_local(
            &vec![0; 8192],
            30,
            2,
            &neighbor_nbt,
            5,
            RegionLimits::default(),
        )
        .unwrap();
        let source_region = region_edit::replace_local(
            &region_with_neighbor,
            region::local_coord(coords.0),
            region::local_coord(coords.1),
            &source_nbt,
            6,
            RegionLimits::default(),
        )
        .unwrap();
        let journal = vec![BlockIdEdit {
            x: 3,
            y: 10,
            z: 4,
            old_id: 1,
            new_id: 3,
        }];
        (source_region, source_nbt, old, new, height, journal)
    }

    #[test]
    fn composes_native_height_transition_and_preserves_unknown_tags_and_neighbor() {
        let (source_region, source_nbt, old, new, height, edits) = setup();
        let original_region = source_region.clone();
        let original_nbt = source_nbt.clone();
        let result = compose_single_chunk_save(SingleChunkSaveRequest {
            source_region: &source_region,
            chunk_coords: (-1, 2),
            source_chunk_nbt: &source_nbt,
            old_chunk: &old,
            new_chunk: &new,
            old_height_map: &height,
            edits: &edits,
            timestamp: 42,
        })
        .unwrap();
        assert_eq!(source_region, original_region);
        assert_eq!(source_nbt, original_nbt);
        assert_eq!(result.height_map, height);
        assert_eq!(result.height_map[(4 << 4) | 3], 11);
        let (root, consumed) = nbt::read_named(&result.chunk_nbt, nbt::Limits::default()).unwrap();
        assert_eq!(consumed, result.chunk_nbt.len());
        let Tag::Compound(root_fields) = root.value else {
            panic!("root")
        };
        let Tag::Compound(level) = &root_fields[0].1 else {
            panic!("Level")
        };
        assert!(level.contains(&("FutureTag".into(), Tag::Long(0x1234_5678))));
        let region_file = RegionFile::open(&result.region_bytes, RegionLimits::default()).unwrap();
        assert_eq!(
            region_file.read_local(31, 2).unwrap().unwrap().nbt,
            result.chunk_nbt
        );
    }

    #[test]
    fn rejects_stale_or_unsafe_inputs_without_mutating_them() {
        let (source_region, source_nbt, old, new, height, edits) = setup();
        let before_region = source_region.clone();
        let before_nbt = source_nbt.clone();
        let request =
            |coords, nbt_bytes: &[u8], journal: &[BlockIdEdit], height_map: &[u8; 256]| {
                compose_single_chunk_save(SingleChunkSaveRequest {
                    source_region: &source_region,
                    chunk_coords: coords,
                    source_chunk_nbt: nbt_bytes,
                    old_chunk: &old,
                    new_chunk: &new,
                    old_height_map: height_map,
                    edits: journal,
                    timestamp: 42,
                })
            };
        assert!(request((0, 2), &source_nbt, &edits, &height).is_err());
        let wrong_height = [1; 256];
        assert!(request((-1, 2), &source_nbt, &edits, &wrong_height).is_err());
        let mut unsafe_edits = edits.clone();
        unsafe_edits[0].new_id = 54;
        assert!(request((-1, 2), &source_nbt, &unsafe_edits, &height).is_err());
        let mut relighting_edit = edits.clone();
        relighting_edit[0].new_id = 0;
        assert!(request((-1, 2), &source_nbt, &relighting_edit, &height).is_err());
        assert_eq!(source_region, before_region);
        assert_eq!(source_nbt, before_nbt);

        let coords = (-1, 2);
        let mut old_with_unknown = old.clone();
        old_with_unknown
            .set(
                0,
                0,
                0,
                BlockData {
                    id: 6,
                    ..Default::default()
                },
            )
            .unwrap();
        let mut new_with_unknown = old_with_unknown.clone();
        new_with_unknown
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
        let unknown_source_nbt = nbt::write_named(
            &chunk_root(coords, &old_with_unknown, &height),
            nbt::Limits::default(),
        )
        .unwrap();
        let unknown_source_region = region_edit::replace_local(
            &vec![0; 8192],
            region::local_coord(coords.0),
            region::local_coord(coords.1),
            &unknown_source_nbt,
            5,
            RegionLimits::default(),
        )
        .unwrap();
        assert!(
            compose_single_chunk_save(SingleChunkSaveRequest {
                source_region: &unknown_source_region,
                chunk_coords: coords,
                source_chunk_nbt: &unknown_source_nbt,
                old_chunk: &old_with_unknown,
                new_chunk: &new_with_unknown,
                old_height_map: &height,
                edits: &edits,
                timestamp: 42,
            })
            .is_err()
        );
    }

    #[test]
    fn rejects_nonempty_tile_entities_and_journal_that_does_not_replay_final_chunk() {
        let (source_region, source_nbt, old, new, height, edits) = setup();
        let (mut root, _) = nbt::read_named(&source_nbt, nbt::Limits::default()).unwrap();
        let Tag::Compound(root_fields) = &mut root.value else {
            unreachable!()
        };
        let Tag::Compound(level) = &mut root_fields[0].1 else {
            unreachable!()
        };
        let Tag::List { values, .. } = &mut level
            .iter_mut()
            .find(|(name, _)| name == "TileEntities")
            .unwrap()
            .1
        else {
            unreachable!()
        };
        values.push(Tag::Compound(vec![(
            "id".into(),
            Tag::String("Unknown".into()),
        )]));
        let with_tile_entity = nbt::write_named(&root, nbt::Limits::default()).unwrap();
        let with_tile_region = region_edit::replace_local(
            &vec![0; 8192],
            31,
            2,
            &with_tile_entity,
            5,
            RegionLimits::default(),
        )
        .unwrap();
        assert!(
            compose_single_chunk_save(SingleChunkSaveRequest {
                source_region: &with_tile_region,
                chunk_coords: (-1, 2),
                source_chunk_nbt: &with_tile_entity,
                old_chunk: &old,
                new_chunk: &new,
                old_height_map: &height,
                edits: &edits,
                timestamp: 42,
            })
            .is_err()
        );

        let incomplete = &edits[..0];
        assert!(
            compose_single_chunk_save(SingleChunkSaveRequest {
                source_region: &source_region,
                chunk_coords: (-1, 2),
                source_chunk_nbt: &source_nbt,
                old_chunk: &old,
                new_chunk: &new,
                old_height_map: &height,
                edits: incomplete,
                timestamp: 42,
            })
            .is_err()
        );

        let mut wrong_old_id = edits.clone();
        wrong_old_id[0].old_id = 4;
        let mut duplicate_coordinate = edits.clone();
        duplicate_coordinate.push(BlockIdEdit {
            old_id: 3,
            new_id: 1,
            ..edits[0]
        });
        for journal in [&wrong_old_id, &duplicate_coordinate] {
            assert!(
                compose_single_chunk_save(SingleChunkSaveRequest {
                    source_region: &source_region,
                    chunk_coords: (-1, 2),
                    source_chunk_nbt: &source_nbt,
                    old_chunk: &old,
                    new_chunk: &new,
                    old_height_map: &height,
                    edits: journal,
                    timestamp: 42,
                })
                .is_err()
            );
        }
    }
}
