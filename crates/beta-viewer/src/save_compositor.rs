//! In-memory composition of one edited Beta chunk into McRegion bytes via
//! the accepted `beta_core::save` native primitives (`to.a` field set,
//! `qj` allocation policy through `region_edit::replace_native`).
//!
//! Only block-ID edits that preserve native opacity and emission are
//! accepted, because light arrays are carried over unchanged. The legacy
//! [`compose_single_chunk_save`] entry point preserves unknown source tags
//! and entity lists; [`compose_native_chunk_save`] is the bounded strict
//! path used by the viewer save transaction and probe, requiring empty
//! entity/tile-entity lists and no unknown chunk tags. Neither entry point
//! touches the filesystem, level.dat, player state, or the viewer's live
//! world by itself.

use beta_core::{
    chunk::{BLOCKS_LEN, ChunkData, NIBBLES_LEN},
    chunk_edit::ChunkEditError,
    height_map::{self, HeightMapError, apply_height_after_block_edit},
    light::{emission_level, opacity_level},
    nbt::{self, NamedTag, Tag, TagType},
    region::{self, RegionError, RegionFile, RegionLimits},
    region_edit,
    save::{NativeChunkState, SaveError as CoreSaveError, with_native_chunk_fields},
    world::LoadedChunk,
};
use std::{collections::HashSet, error::Error, fmt};

/// The eleven field names written by native `to.a(lm, fd, nu)`.
const NATIVE_LEVEL_FIELDS: [&str; 11] = [
    "xPos",
    "zPos",
    "LastUpdate",
    "Blocks",
    "Data",
    "SkyLight",
    "BlockLight",
    "HeightMap",
    "TerrainPopulated",
    "Entities",
    "TileEntities",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockIdEdit {
    pub x: u8,
    pub y: u8,
    pub z: u8,
    pub old_id: u8,
    pub new_id: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SaveComposeError {
    Invalid(&'static str),
    Nbt(nbt::NbtError),
    Chunk(ChunkEditError),
    HeightMap(HeightMapError),
    Region(RegionError),
    CoreSave(CoreSaveError),
}

impl fmt::Display for SaveComposeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(reason) => f.write_str(reason),
            Self::Nbt(error) => write!(f, "NBT: {error}"),
            Self::Chunk(error) => write!(f, "chunk edit: {error}"),
            Self::HeightMap(error) => write!(f, "height map: {error}"),
            Self::Region(error) => write!(f, "region: {error}"),
            Self::CoreSave(error) => write!(f, "core save primitive: {error}"),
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

impl From<CoreSaveError> for SaveComposeError {
    fn from(value: CoreSaveError) -> Self {
        Self::CoreSave(value)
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
    /// Bytes the region file grew by under the native `qj` allocator
    /// (feeds the native `SizeOnDisk` policy); zero for rewrite/reuse.
    pub allocation_delta_bytes: u64,
}

/// Validate and compose one edited chunk entirely in memory.
///
/// The source NBT, typed old chunk, and old height map must agree exactly. The
/// chunk must carry an explicit empty `TileEntities` list (either empty-list
/// element type, as written by native and by older synthetic writers). Each
/// transition must preserve native opacity and emission, leaving the source
/// light arrays valid; there is no block-ID allowlist, matching native
/// `to.a`, which serializes whatever IDs the chunk holds. The eleven native
/// fields are applied through `beta_core::save::with_native_chunk_fields`
/// (source `LastUpdate`/`TerrainPopulated` and entity lists are carried
/// over; missing native fields are appended), the height transition is
/// replayed in journal order, and the region slot is replaced under the
/// native `qj` allocation policy. Other region slots and unknown NBT tags
/// are retained. Any failed check returns without changing caller inputs.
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

    let mut replayed_blocks = old_blocks.to_vec();
    let mut replayed_height = old_height;
    let opacity = std::array::from_fn(|id| opacity_level(id as u8));
    let mut edited_cells = HashSet::with_capacity(request.edits.len());
    for edit in request.edits {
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

    // Native `to.a` state carried over from the source tree. Missing
    // LastUpdate/TerrainPopulated (synthetic legacy roots) default to the
    // loader defaults; the strict native entry point below supplies
    // LastUpdate from the level Time explicitly.
    let last_update = optional_long(level_fields, "LastUpdate")?;
    let terrain_populated = optional_byte_bool(level_fields, "TerrainPopulated")?;
    let entities = list_values(level_fields, "Entities")?;
    let tile_entities = list_values(level_fields, "TileEntities")?;
    let state = NativeChunkState {
        x: chunk_x,
        z: chunk_z,
        last_update,
        terrain_populated,
        data: request.new_chunk,
        height_map: &replayed_height,
        entities: &entities,
        tile_entities: &tile_entities,
    };
    let updated_root = with_native_chunk_fields(&source_root, &state)?;

    let chunk_nbt = nbt::write_named(&updated_root, nbt::Limits::default())?;
    let (_round_trip, encoded_len) = nbt::read_named(&chunk_nbt, nbt::Limits::default())?;
    // Field order is canonicalized by the Java-HashMap-order writer, so only
    // exact consumption (not tree-order equality) is required here.
    if encoded_len != chunk_nbt.len() {
        return Err(SaveComposeError::Invalid(
            "updated chunk NBT failed round trip",
        ));
    }

    let written = region_edit::replace_native(
        request.source_region,
        local_x,
        local_z,
        &chunk_nbt,
        request.timestamp,
        limits,
    )?;
    verify_region_slots_unchanged(
        request.source_region,
        &written.bytes,
        (local_x, local_z),
        &chunk_nbt,
        request.timestamp,
        limits,
    )?;
    Ok(ComposedChunkSave {
        region_bytes: written.bytes,
        chunk_nbt,
        height_map: replayed_height,
        allocation_delta_bytes: written.allocation_delta_bytes,
    })
}

/// Request for the strict bounded native composition path.
pub struct NativeSingleChunkSaveRequest<'a> {
    pub source_region: &'a [u8],
    pub chunk_coords: (i32, i32),
    /// Exact uncompressed NBT payload currently stored in the region slot;
    /// must equal `loaded_old.raw_nbt`.
    pub source_chunk_nbt: &'a [u8],
    pub loaded_old: &'a LoadedChunk,
    /// Ordered block-ID journal yielding the new chunk.
    pub edits: &'a [BlockIdEdit],
    /// Native `fd.t()` value written as `LastUpdate` (the level `Time`).
    pub last_update: i64,
    pub timestamp: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeComposedChunkSave {
    pub region_bytes: Vec<u8>,
    pub chunk_nbt: Vec<u8>,
    pub height_map: [u8; 256],
    pub new_chunk: ChunkData,
    pub allocation_delta_bytes: u64,
}

/// Strict native composition used by the viewer save transaction and probe:
/// the loaded source chunk must have empty `Entities`/`TileEntities` and no
/// unknown root/Level tags (outside the eleven native `to.a` fields), so the
/// preserved-tree writer produces exactly the fresh native tree. Edits must
/// preserve opacity/emission and match the loaded blocks; the height map is
/// advanced edit by edit exactly as `beta_core::save` consumers do, and the
/// region slot is replaced under the native `qj` allocation policy.
pub fn compose_native_chunk_save(
    request: NativeSingleChunkSaveRequest<'_>,
) -> Result<NativeComposedChunkSave, SaveComposeError> {
    let limits = RegionLimits::default();
    let (chunk_x, chunk_z) = request.chunk_coords;
    if (request.loaded_old.x, request.loaded_old.z) != request.chunk_coords {
        return Err(SaveComposeError::Invalid(
            "loaded chunk coordinates do not match the request",
        ));
    }
    if request.loaded_old.raw_nbt != request.source_chunk_nbt {
        return Err(SaveComposeError::Invalid(
            "loaded chunk does not match the requested source NBT",
        ));
    }
    if !request.loaded_old.entities.is_empty() || !request.loaded_old.tile_entities.is_empty() {
        return Err(SaveComposeError::Invalid(
            "strict native save requires empty Entities and TileEntities",
        ));
    }
    let root_fields = root_fields(&request.loaded_old.root)?;
    if root_fields.len() != 1 || root_fields[0].0 != "Level" {
        return Err(SaveComposeError::Invalid(
            "strict native save requires a sole Level root field",
        ));
    }
    let Tag::Compound(level_fields) = &root_fields[0].1 else {
        return Err(SaveComposeError::Invalid("chunk Level is not a compound"));
    };
    for (name, _) in level_fields {
        if !NATIVE_LEVEL_FIELDS.contains(&name.as_str()) {
            return Err(SaveComposeError::Invalid(
                "chunk carries an unknown Level tag outside the bounded native contract",
            ));
        }
    }
    for name in NATIVE_LEVEL_FIELDS {
        unique_field(level_fields, name)?;
    }
    if request.edits.is_empty() {
        return Err(SaveComposeError::Invalid("edit journal is empty"));
    }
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

    let mut data = request.loaded_old.data.clone();
    let mut height_map = request.loaded_old.height_map;
    let opacity = std::array::from_fn(|id| opacity_level(id as u8));
    let mut edited_cells = HashSet::with_capacity(request.edits.len());
    for edit in request.edits {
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
        if !edited_cells.insert((edit.x, edit.y, edit.z)) {
            return Err(SaveComposeError::Invalid(
                "edit journal contains a duplicate coordinate",
            ));
        }
        let block = data
            .get(edit.x, edit.y, edit.z)
            .map_err(|_| SaveComposeError::Invalid("edit coordinate is outside the chunk"))?;
        if block.id != edit.old_id {
            return Err(SaveComposeError::Invalid(
                "edit journal old ID does not match loaded chunk",
            ));
        }
        data.set(
            edit.x,
            edit.y,
            edit.z,
            beta_core::chunk::BlockData {
                id: edit.new_id,
                ..block
            },
        )
        .map_err(|_| SaveComposeError::Invalid("edit coordinate is outside the chunk"))?;
        apply_height_after_block_edit(
            &mut height_map,
            data.raw_arrays().0,
            usize::from(edit.x),
            usize::from(edit.y),
            usize::from(edit.z),
            edit.new_id,
            &opacity,
        )?;
    }

    let state = NativeChunkState {
        x: chunk_x,
        z: chunk_z,
        last_update: request.last_update,
        terrain_populated: request.loaded_old.terrain_populated,
        data: &data,
        height_map: &height_map,
        entities: &request.loaded_old.entities,
        tile_entities: &request.loaded_old.tile_entities,
    };
    let updated_root = with_native_chunk_fields(&request.loaded_old.root, &state)?;
    let chunk_nbt = nbt::write_named(&updated_root, nbt::Limits::default())?;
    let (_round_trip, encoded_len) = nbt::read_named(&chunk_nbt, nbt::Limits::default())?;
    // Field order is canonicalized by the Java-HashMap-order writer, so only
    // exact consumption (not tree-order equality) is required here.
    if encoded_len != chunk_nbt.len() {
        return Err(SaveComposeError::Invalid(
            "updated chunk NBT failed round trip",
        ));
    }
    let written = region_edit::replace_native(
        request.source_region,
        local_x,
        local_z,
        &chunk_nbt,
        request.timestamp,
        limits,
    )?;
    verify_region_slots_unchanged(
        request.source_region,
        &written.bytes,
        (local_x, local_z),
        &chunk_nbt,
        request.timestamp,
        limits,
    )?;
    Ok(NativeComposedChunkSave {
        region_bytes: written.bytes,
        chunk_nbt,
        height_map,
        new_chunk: data,
        allocation_delta_bytes: written.allocation_delta_bytes,
    })
}

/// Diff two chunk states into a block-ID journal, in deterministic
/// `(x, z, y)` order. Any metadata or light difference is rejected: this
/// save path carries light arrays over unchanged.
pub fn diff_block_edits(
    old: &ChunkData,
    new: &ChunkData,
) -> Result<Vec<BlockIdEdit>, SaveComposeError> {
    let mut edits = Vec::new();
    for x in 0..16_u8 {
        for z in 0..16_u8 {
            for y in 0..128_u8 {
                let before = old
                    .get(x, y, z)
                    .map_err(|_| SaveComposeError::Invalid("chunk coordinate out of range"))?;
                let after = new
                    .get(x, y, z)
                    .map_err(|_| SaveComposeError::Invalid("chunk coordinate out of range"))?;
                if before == after {
                    continue;
                }
                if before.metadata != after.metadata
                    || before.block_light != after.block_light
                    || before.sky_light != after.sky_light
                {
                    return Err(SaveComposeError::Invalid(
                        "chunk diff changes metadata or light, which this save path does not support",
                    ));
                }
                edits.push(BlockIdEdit {
                    x,
                    y,
                    z,
                    old_id: before.id,
                    new_id: after.id,
                });
            }
        }
    }
    Ok(edits)
}

/// One ordered block-ID/metadata journal entry for the full SAVE-002 save.
/// Unlike [`BlockIdEdit`], a metadata-only transition (`old_id == new_id`,
/// different metadata) is meaningful and accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FullBlockEdit {
    pub x: u8,
    pub y: u8,
    pub z: u8,
    pub old_id: u8,
    pub new_id: u8,
    pub old_meta: u8,
    pub new_meta: u8,
}

/// Request for the full native chunk composition used by SAVE-002.
pub struct FullChunkSaveRequest<'a> {
    pub chunk_coords: (i32, i32),
    /// Loaded source chunk; its `Entities`/`TileEntities` are preserved
    /// opaquely and its `TerrainPopulated`/`HeightMap` seed the fresh tree.
    pub source: &'a LoadedChunk,
    /// Live chunk data after all edits. Light arrays must still equal the
    /// source arrays: light-changing edits are rejected (the SAVE-002
    /// contract only classifies brightness-preserving and metadata edits).
    pub live: &'a ChunkData,
    /// Ordered journal replayed from the source chunk to the live chunk.
    pub edits: &'a [FullBlockEdit],
    /// Native `fd.t()` value written as `LastUpdate` (the level `Time`).
    pub last_update: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FullComposedChunkSave {
    pub chunk_nbt: Vec<u8>,
    pub height_map: [u8; 256],
    pub data: ChunkData,
}

/// Compose one full-save chunk as a fresh native `to.a` tree: the eleven
/// native fields only (unknown source Level tags are dropped, like native),
/// live block IDs/metadata, source entities/tile entities preserved
/// opaquely, and the HeightMap advanced edit-by-edit with the native
/// incremental rule (`lm.a`), starting from the source map. Any mismatch
/// between the journal, the live chunk and the source is an error with no
/// partial output.
pub fn compose_full_chunk_save(
    request: FullChunkSaveRequest<'_>,
) -> Result<FullComposedChunkSave, SaveComposeError> {
    let (chunk_x, chunk_z) = request.chunk_coords;
    if (request.source.x, request.source.z) != request.chunk_coords {
        return Err(SaveComposeError::Invalid(
            "source chunk coordinates do not match the request",
        ));
    }
    let mut data = request.source.data.clone();
    let mut height_map = request.source.height_map;
    let opacity = std::array::from_fn(|id| opacity_level(id as u8));
    let mut edited_cells = HashSet::with_capacity(request.edits.len());
    for edit in request.edits {
        if edit.old_id == edit.new_id && edit.old_meta == edit.new_meta {
            return Err(SaveComposeError::Invalid("edit does not change the block"));
        }
        if edit.old_id != edit.new_id
            && (opacity_level(edit.old_id) != opacity_level(edit.new_id)
                || emission_level(edit.old_id) != emission_level(edit.new_id))
        {
            return Err(SaveComposeError::Invalid(
                "edit changes native opacity or emission and needs light reconciliation",
            ));
        }
        if !edited_cells.insert((edit.x, edit.y, edit.z)) {
            return Err(SaveComposeError::Invalid(
                "edit journal contains a duplicate coordinate",
            ));
        }
        let block = data
            .get(edit.x, edit.y, edit.z)
            .map_err(|_| SaveComposeError::Invalid("edit coordinate is outside the chunk"))?;
        if block.id != edit.old_id || block.metadata != edit.old_meta {
            return Err(SaveComposeError::Invalid(
                "edit journal old state does not match the loaded chunk",
            ));
        }
        data.set(
            edit.x,
            edit.y,
            edit.z,
            beta_core::chunk::BlockData {
                id: edit.new_id,
                metadata: edit.new_meta,
                ..block
            },
        )
        .map_err(|_| SaveComposeError::Invalid("edit coordinate is outside the chunk"))?;
        apply_height_after_block_edit(
            &mut height_map,
            data.raw_arrays().0,
            usize::from(edit.x),
            usize::from(edit.y),
            usize::from(edit.z),
            edit.new_id,
            &opacity,
        )?;
    }
    if data.raw_arrays() != request.live.raw_arrays() {
        return Err(SaveComposeError::Invalid(
            "edit journal does not reproduce the live chunk (metadata or light differs)",
        ));
    }
    let state = NativeChunkState {
        x: chunk_x,
        z: chunk_z,
        last_update: request.last_update,
        terrain_populated: request.source.terrain_populated,
        data: &data,
        height_map: &height_map,
        entities: &request.source.entities,
        tile_entities: &request.source.tile_entities,
    };
    let chunk_nbt = beta_core::save::native_chunk_nbt(&state)?;
    let (_round_trip, encoded_len) = nbt::read_named(&chunk_nbt, nbt::Limits::default())?;
    if encoded_len != chunk_nbt.len() {
        return Err(SaveComposeError::Invalid(
            "updated chunk NBT failed round trip",
        ));
    }
    Ok(FullComposedChunkSave {
        chunk_nbt,
        height_map,
        data,
    })
}

/// Diff two chunk states into a full journal, in deterministic `(x, z, y)`
/// order. Metadata changes are recorded; any light difference is rejected
/// because this save path carries the source light arrays over unchanged.
pub fn diff_full_edits(
    old: &ChunkData,
    new: &ChunkData,
) -> Result<Vec<FullBlockEdit>, SaveComposeError> {
    let mut edits = Vec::new();
    for x in 0..16_u8 {
        for z in 0..16_u8 {
            for y in 0..128_u8 {
                let before = old
                    .get(x, y, z)
                    .map_err(|_| SaveComposeError::Invalid("chunk coordinate out of range"))?;
                let after = new
                    .get(x, y, z)
                    .map_err(|_| SaveComposeError::Invalid("chunk coordinate out of range"))?;
                if before == after {
                    continue;
                }
                if before.block_light != after.block_light || before.sky_light != after.sky_light {
                    return Err(SaveComposeError::Invalid(
                        "chunk diff changes light, which this save path does not support",
                    ));
                }
                edits.push(FullBlockEdit {
                    x,
                    y,
                    z,
                    old_id: before.id,
                    new_id: after.id,
                    old_meta: before.metadata,
                    new_meta: after.metadata,
                });
            }
        }
    }
    Ok(edits)
}

fn optional_long(fields: &[(String, Tag)], name: &'static str) -> Result<i64, SaveComposeError> {
    match unique_field(fields, name)? {
        Some(index) => match &fields[index].1 {
            Tag::Long(value) => Ok(*value),
            _ => Err(SaveComposeError::Invalid(
                "optional chunk field has the wrong NBT type",
            )),
        },
        None => Ok(0),
    }
}

fn optional_byte_bool(
    fields: &[(String, Tag)],
    name: &'static str,
) -> Result<bool, SaveComposeError> {
    match unique_field(fields, name)? {
        Some(index) => match &fields[index].1 {
            Tag::Byte(value) => Ok(*value != 0),
            _ => Err(SaveComposeError::Invalid(
                "optional chunk field has the wrong NBT type",
            )),
        },
        None => Ok(false),
    }
}

fn list_values(fields: &[(String, Tag)], name: &'static str) -> Result<Vec<Tag>, SaveComposeError> {
    match unique_field(fields, name)? {
        Some(index) => match &fields[index].1 {
            Tag::List { values, .. } => Ok(values.clone()),
            _ => Err(SaveComposeError::Invalid(
                "chunk entity field is not a list",
            )),
        },
        None => Ok(Vec::new()),
    }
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
        // Native writers emit an empty Byte list; older synthetic writers
        // emit an empty Compound list. Both denote the same empty list here.
        Tag::List {
            element_type: TagType::Byte | TagType::Compound,
            values,
        } if values.is_empty() => Ok(()),
        Tag::List { values, .. } if !values.is_empty() => Err(SaveComposeError::Invalid(
            "chunk contains unhandled tile entities",
        )),
        _ => Err(SaveComposeError::Invalid(
            "TileEntities must be an explicit empty list",
        )),
    }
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
        unsafe_edits[0].new_id = 50;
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
        // Native `to.a` serializes any block IDs the chunk holds; a sapling
        // elsewhere in the chunk is not a reason to reject the save.
        let composed = compose_single_chunk_save(SingleChunkSaveRequest {
            source_region: &unknown_source_region,
            chunk_coords: coords,
            source_chunk_nbt: &unknown_source_nbt,
            old_chunk: &old_with_unknown,
            new_chunk: &new_with_unknown,
            old_height_map: &height,
            edits: &edits,
            timestamp: 42,
        })
        .unwrap();
        let loaded = beta_core::world::load_chunk_nbt(
            composed.chunk_nbt.clone(),
            coords,
            nbt::Limits::default(),
        )
        .unwrap();
        assert_eq!(loaded.data.get(0, 0, 0).unwrap().id, 6);
        assert_eq!(loaded.data.get(3, 10, 4).unwrap().id, 3);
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

    fn native_root(coords: (i32, i32), chunk: &ChunkData, height: &[u8; 256]) -> NamedTag {
        let (blocks, data, block_light, sky_light) = chunk.raw_arrays();
        let array = |bytes: &[u8]| Tag::ByteArray(bytes.iter().map(|v| *v as i8).collect());
        NamedTag {
            name: String::new(),
            value: Tag::Compound(vec![(
                "Level".into(),
                Tag::Compound(vec![
                    ("xPos".into(), Tag::Int(coords.0)),
                    ("zPos".into(), Tag::Int(coords.1)),
                    ("LastUpdate".into(), Tag::Long(99)),
                    ("Blocks".into(), array(blocks)),
                    ("Data".into(), array(data)),
                    ("SkyLight".into(), array(sky_light)),
                    ("BlockLight".into(), array(block_light)),
                    ("HeightMap".into(), array(height)),
                    ("TerrainPopulated".into(), Tag::Byte(1)),
                    (
                        "Entities".into(),
                        Tag::List {
                            element_type: TagType::Byte,
                            values: vec![],
                        },
                    ),
                    (
                        "TileEntities".into(),
                        Tag::List {
                            element_type: TagType::Byte,
                            values: vec![],
                        },
                    ),
                ]),
            )]),
        }
    }

    #[test]
    fn native_compose_applies_edits_under_native_region_policy() {
        let coords = (0, 0);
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
        let mut height = [0_u8; 256];
        height[(4 << 4) | 3] = 11;
        let source_nbt =
            nbt::write_named(&native_root(coords, &old, &height), nbt::Limits::default()).unwrap();
        let source_region = region_edit::replace_local(
            &vec![0; 8192],
            0,
            0,
            &source_nbt,
            5,
            RegionLimits::default(),
        )
        .unwrap();
        let record = RegionFile::open(&source_region, RegionLimits::default())
            .unwrap()
            .read_local(0, 0)
            .unwrap()
            .unwrap();
        let loaded =
            beta_core::world::load_chunk_nbt(record.nbt, coords, nbt::Limits::default()).unwrap();
        let edits = [BlockIdEdit {
            x: 3,
            y: 10,
            z: 4,
            old_id: 1,
            new_id: 3,
        }];
        let result = compose_native_chunk_save(NativeSingleChunkSaveRequest {
            source_region: &source_region,
            chunk_coords: coords,
            source_chunk_nbt: &source_nbt,
            loaded_old: &loaded,
            edits: &edits,
            last_update: 1437,
            timestamp: 42,
        })
        .unwrap();
        assert_eq!(result.new_chunk.get(3, 10, 4).unwrap().id, 3);
        assert_eq!(result.height_map[(4 << 4) | 3], 11);
        let reloaded = beta_core::world::load_chunk_nbt(
            result.chunk_nbt.clone(),
            coords,
            nbt::Limits::default(),
        )
        .unwrap();
        assert_eq!(reloaded.last_update, 1437);
        assert!(reloaded.terrain_populated);
        let region = RegionFile::open(&result.region_bytes, RegionLimits::default()).unwrap();
        let slot = region.read_local(0, 0).unwrap().unwrap();
        assert_eq!(slot.nbt, result.chunk_nbt);
        assert_eq!(slot.timestamp, 42);

        // Opacity-changing and stale-loaded requests fail without output.
        let bad = [BlockIdEdit {
            x: 3,
            y: 10,
            z: 4,
            old_id: 1,
            new_id: 0,
        }];
        assert!(
            compose_native_chunk_save(NativeSingleChunkSaveRequest {
                source_region: &source_region,
                chunk_coords: coords,
                source_chunk_nbt: &source_nbt,
                loaded_old: &loaded,
                edits: &bad,
                last_update: 1437,
                timestamp: 42,
            })
            .is_err()
        );
        assert!(
            compose_native_chunk_save(NativeSingleChunkSaveRequest {
                source_region: &source_region,
                chunk_coords: coords,
                source_chunk_nbt: b"stale",
                loaded_old: &loaded,
                edits: &edits,
                last_update: 1437,
                timestamp: 42,
            })
            .is_err()
        );
    }

    #[test]
    fn diff_block_edits_tracks_ids_and_rejects_metadata_or_light_changes() {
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
        assert_eq!(
            diff_block_edits(&old, &new).unwrap(),
            vec![BlockIdEdit {
                x: 3,
                y: 10,
                z: 4,
                old_id: 1,
                new_id: 3,
            }]
        );
        assert!(diff_block_edits(&old, &old).unwrap().is_empty());
        let mut meta = old.clone();
        meta.set(
            3,
            10,
            4,
            BlockData {
                id: 1,
                metadata: 2,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(diff_block_edits(&old, &meta).is_err());
        let mut lit = old.clone();
        lit.set(
            3,
            10,
            4,
            BlockData {
                id: 1,
                sky_light: 3,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(diff_block_edits(&old, &lit).is_err());
    }

    fn loaded_with(
        coords: (i32, i32),
        chunk: &ChunkData,
        height: &[u8; 256],
        entities: Vec<Tag>,
        tiles: Vec<Tag>,
    ) -> LoadedChunk {
        let state = NativeChunkState {
            x: coords.0,
            z: coords.1,
            last_update: 99,
            terrain_populated: true,
            data: chunk,
            height_map: height,
            entities: &entities,
            tile_entities: &tiles,
        };
        let nbt = beta_core::save::native_chunk_nbt(&state).unwrap();
        beta_core::world::load_chunk_nbt(nbt, coords, nbt::Limits::default()).unwrap()
    }

    #[test]
    fn full_compose_preserves_entities_tiles_and_replays_height() {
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
        old.set(
            3,
            9,
            4,
            BlockData {
                id: 1,
                ..Default::default()
            },
        )
        .unwrap();
        let mut height = [0_u8; 256];
        height[(4 << 4) | 3] = 11;
        let entity = Tag::Compound(vec![("id".into(), Tag::String("Sheep".into()))]);
        let tile = Tag::Compound(vec![("id".into(), Tag::String("Chest".into()))]);
        let loaded = loaded_with(
            (0, -3),
            &old,
            &height,
            vec![entity.clone()],
            vec![tile.clone()],
        );
        let mut live = old.clone();
        // Break the top stone: height falls back to the block below.
        live.set(
            3,
            10,
            4,
            BlockData {
                id: 3,
                ..Default::default()
            },
        )
        .unwrap();
        let edits = diff_full_edits(&old, &live).unwrap();
        let result = compose_full_chunk_save(FullChunkSaveRequest {
            chunk_coords: (0, -3),
            source: &loaded,
            live: &live,
            edits: &edits,
            last_update: 1437,
        })
        .unwrap();
        assert_eq!(result.height_map[(4 << 4) | 3], 11);
        let reloaded = beta_core::world::load_chunk_nbt(
            result.chunk_nbt.clone(),
            (0, -3),
            nbt::Limits::default(),
        )
        .unwrap();
        assert_eq!(reloaded.data.get(3, 10, 4).unwrap().id, 3);
        assert_eq!(reloaded.entities, vec![entity]);
        assert_eq!(reloaded.tile_entities, vec![tile]);
        assert_eq!(reloaded.last_update, 1437);
        // Fresh native tree: exactly the eleven to.a Level fields.
        let Tag::Compound(root) = &reloaded.root.value else {
            panic!("root");
        };
        assert_eq!(root.len(), 1);
        let Tag::Compound(level) = &root[0].1 else {
            panic!("Level");
        };
        assert_eq!(level.len(), 11);
    }

    #[test]
    fn full_compose_accepts_metadata_only_and_rejects_light_and_opacity_edits() {
        let mut old = ChunkData::new();
        old.set(
            10,
            68,
            2,
            BlockData {
                id: 17,
                metadata: 0,
                ..Default::default()
            },
        )
        .unwrap();
        let mut height = [0_u8; 256];
        height[(2 << 4) | 10] = 69;
        let loaded = loaded_with((-2, -3), &old, &height, vec![], vec![]);
        let mut live = old.clone();
        live.set(
            10,
            68,
            2,
            BlockData {
                id: 17,
                metadata: 1,
                ..Default::default()
            },
        )
        .unwrap();
        let edits = diff_full_edits(&old, &live).unwrap();
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].old_meta, 0);
        assert_eq!(edits[0].new_meta, 1);
        let result = compose_full_chunk_save(FullChunkSaveRequest {
            chunk_coords: (-2, -3),
            source: &loaded,
            live: &live,
            edits: &edits,
            last_update: 20000,
        })
        .unwrap();
        assert_eq!(result.data.get(10, 68, 2).unwrap().metadata, 1);
        assert_eq!(result.height_map[(2 << 4) | 10], 69);

        // Light-changing live state is rejected by the diff.
        let mut lit = live.clone();
        lit.set(
            10,
            68,
            2,
            BlockData {
                id: 17,
                metadata: 1,
                sky_light: 3,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(diff_full_edits(&old, &lit).is_err());

        // Opacity-changing journal entries are rejected by the composer.
        let bad = [FullBlockEdit {
            x: 10,
            y: 68,
            z: 2,
            old_id: 17,
            new_id: 0,
            old_meta: 0,
            new_meta: 0,
        }];
        let mut air = old.clone();
        air.set(
            10,
            68,
            2,
            BlockData {
                id: 0,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            compose_full_chunk_save(FullChunkSaveRequest {
                chunk_coords: (-2, -3),
                source: &loaded,
                live: &air,
                edits: &bad,
                last_update: 1,
            })
            .is_err()
        );
    }
}
