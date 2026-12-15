//! Deterministic native-save primitives for Beta 1.7.3.
//!
//! This module models the byte-level policies of the pinned client save
//! handler (`to.a` chunk serialization, `qj.a` region allocation and the
//! `ei`/`mx` level metadata policy) as pure in-memory functions. It does not
//! access the filesystem and does not implement the full native player writer
//! (`gs.d`): player edits here cover only the bounded supported fields
//! (`Pos`, `Health`, `Air`, `Fire` and main inventory slots 0-35) and retain
//! every other player field opaquely. Compressed bytes produced here use
//! Rust flate2 and therefore never byte-match Java's Deflater/GZIP output;
//! canonical comparisons use the decompressed payloads and projections in
//! this module instead.

use std::{error::Error, fmt};

use flate2::{Compression, write::GzEncoder};
use std::io::Write;

use crate::{
    chunk::ChunkData,
    chunk_edit::ChunkEditError,
    height_map::HeightMapError,
    nbt::{self, Limits, NamedTag, Tag, TagType},
    region::{RegionError, RegionFile, RegionLimits},
    world::LoadedChunk,
};

/// Native `mx.a(ei, List)` stamps this level version on every level write.
pub const NATIVE_LEVEL_VERSION: i32 = 19132;

/// Byte size of one McRegion sector in the native `qj` allocator.
pub const REGION_SECTOR_BYTES: usize = 4096;

/// Errors produced by the save primitives in this module.
#[derive(Debug, Clone, PartialEq)]
pub enum SaveError {
    Nbt(nbt::NbtError),
    Region(RegionError),
    ChunkEdit(ChunkEditError),
    HeightMap(HeightMapError),
    InvalidRoot,
    InvalidLevel,
    InvalidData,
    InvalidPlayer,
    DuplicateField(&'static str),
    MissingField(&'static str),
    InvalidFieldType(&'static str),
    InvalidList(&'static str),
    InvalidArgument(&'static str),
    LimitExceeded(&'static str),
    DuplicateCanonicalField,
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Nbt(error) => write!(f, "NBT: {error}"),
            Self::Region(error) => write!(f, "region: {error}"),
            Self::ChunkEdit(error) => write!(f, "chunk edit: {error}"),
            Self::HeightMap(error) => write!(f, "height map: {error}"),
            Self::InvalidRoot => f.write_str("chunk/level root must be an NBT compound"),
            Self::InvalidLevel => f.write_str("chunk Level must be an NBT compound"),
            Self::InvalidData => f.write_str("level Data must be an NBT compound"),
            Self::InvalidPlayer => f.write_str("level Player must be an NBT compound"),
            Self::DuplicateField(name) => write!(f, "duplicate field {name}"),
            Self::MissingField(name) => write!(f, "missing field {name}"),
            Self::InvalidFieldType(name) => write!(f, "field {name} has an unexpected NBT type"),
            Self::InvalidList(name) => write!(f, "field {name} must be a compound tag list"),
            Self::InvalidArgument(name) => write!(f, "invalid argument: {name}"),
            Self::LimitExceeded(name) => write!(f, "save {name} limit exceeded"),
            Self::DuplicateCanonicalField => {
                f.write_str("duplicate compound field in canonical projection")
            }
        }
    }
}

impl Error for SaveError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Nbt(error) => Some(error),
            Self::Region(error) => Some(error),
            Self::ChunkEdit(error) => Some(error),
            Self::HeightMap(error) => Some(error),
            _ => None,
        }
    }
}

impl From<nbt::NbtError> for SaveError {
    fn from(value: nbt::NbtError) -> Self {
        Self::Nbt(value)
    }
}

impl From<RegionError> for SaveError {
    fn from(value: RegionError) -> Self {
        Self::Region(value)
    }
}

impl From<ChunkEditError> for SaveError {
    fn from(value: ChunkEditError) -> Self {
        Self::ChunkEdit(value)
    }
}

impl From<HeightMapError> for SaveError {
    fn from(value: HeightMapError) -> Self {
        Self::HeightMap(value)
    }
}

/// Borrowed state consumed by the native `to.a(lm, fd, nu)` writer model.
///
/// `last_update` is the value native code writes from `fd.t()`, i.e. the
/// world `Time` held by the level metadata at save time. Entity and tile
/// entity tags must be compounds, matching the native lists, which only ever
/// contain serialized entity/tile-entity compounds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NativeChunkState<'a> {
    pub x: i32,
    pub z: i32,
    pub last_update: i64,
    pub terrain_populated: bool,
    pub data: &'a ChunkData,
    pub height_map: &'a [u8; 256],
    pub entities: &'a [Tag],
    pub tile_entities: &'a [Tag],
}

impl<'a> NativeChunkState<'a> {
    /// Build a state from an already loaded chunk, with `fd.t()` supplied by
    /// the caller (the level `Time` value at save time).
    #[must_use]
    pub fn from_loaded(loaded: &'a LoadedChunk, last_update: i64) -> Self {
        Self {
            x: loaded.x,
            z: loaded.z,
            last_update,
            terrain_populated: loaded.terrain_populated,
            data: &loaded.data,
            height_map: &loaded.height_map,
            entities: &loaded.entities,
            tile_entities: &loaded.tile_entities,
        }
    }
}

fn byte_array(bytes: &[u8]) -> Tag {
    Tag::ByteArray(bytes.iter().map(|byte| *byte as i8).collect())
}

/// Serialize a tag slice with native `sp` list semantics: an empty list is
/// written with element type Byte (1), a non-empty list with the type of its
/// first element. All elements must share that type.
pub fn native_list(field: &'static str, tags: &[Tag]) -> Result<Tag, SaveError> {
    if tags.is_empty() {
        return Ok(Tag::List {
            element_type: TagType::Byte,
            values: Vec::new(),
        });
    }
    let element_type = tags[0].tag_type();
    if element_type != TagType::Compound || tags.iter().any(|tag| tag.tag_type() != element_type) {
        return Err(SaveError::InvalidList(field));
    }
    Ok(Tag::List {
        element_type,
        values: tags.to_vec(),
    })
}

/// Build the exact `Level` compound written by native `to.a(lm, fd, nu)`, in
/// the native insertion order: `xPos`, `zPos`, `LastUpdate`, `Blocks`,
/// `Data`, `SkyLight`, `BlockLight`, `HeightMap`, `TerrainPopulated`,
/// `Entities`, `TileEntities`. The NBT writer then emits the compound in
/// Java HashMap bucket order, exactly as the native writer does.
pub fn native_level_tag(state: &NativeChunkState<'_>) -> Result<Tag, SaveError> {
    let (blocks, data, block_light, sky_light) = state.data.raw_arrays();
    Ok(Tag::Compound(vec![
        ("xPos".into(), Tag::Int(state.x)),
        ("zPos".into(), Tag::Int(state.z)),
        ("LastUpdate".into(), Tag::Long(state.last_update)),
        ("Blocks".into(), byte_array(blocks)),
        ("Data".into(), byte_array(data)),
        ("SkyLight".into(), byte_array(sky_light)),
        ("BlockLight".into(), byte_array(block_light)),
        ("HeightMap".into(), byte_array(state.height_map)),
        (
            "TerrainPopulated".into(),
            Tag::Byte(i8::from(state.terrain_populated)),
        ),
        ("Entities".into(), native_list("Entities", state.entities)?),
        (
            "TileEntities".into(),
            native_list("TileEntities", state.tile_entities)?,
        ),
    ]))
}

/// Build the exact unnamed chunk root `{Level: ...}` written by native
/// `ld.a(fd, lm)`. Like the native writer, this fresh tree contains only the
/// eleven `to.a` fields; unknown source tags are not carried over.
pub fn native_chunk_root(state: &NativeChunkState<'_>) -> Result<NamedTag, SaveError> {
    Ok(NamedTag {
        name: String::new(),
        value: Tag::Compound(vec![("Level".into(), native_level_tag(state)?)]),
    })
}

/// Encode the exact decompressed chunk NBT record for `state`.
pub fn native_chunk_nbt(state: &NativeChunkState<'_>) -> Result<Vec<u8>, SaveError> {
    let root = native_chunk_root(state)?;
    let bytes = nbt::write_named(&root, Limits::default())?;
    let (_, consumed) = nbt::read_named(&bytes, Limits::default())?;
    if consumed != bytes.len() {
        return Err(SaveError::LimitExceeded("chunk NBT round trip"));
    }
    Ok(bytes)
}

fn unique_index(fields: &[(String, Tag)], name: &'static str) -> Result<Option<usize>, SaveError> {
    let mut found = None;
    for (index, (key, _)) in fields.iter().enumerate() {
        if key == name && found.replace(index).is_some() {
            return Err(SaveError::DuplicateField(name));
        }
    }
    Ok(found)
}

fn compound_fields(tag: &Tag, error: SaveError) -> Result<&[(String, Tag)], SaveError> {
    match tag {
        Tag::Compound(fields) => Ok(fields),
        _ => Err(error),
    }
}

/// Return the unique `Data` fields of a level root.
pub fn level_data_fields(root: &NamedTag) -> Result<&[(String, Tag)], SaveError> {
    let fields = compound_fields(&root.value, SaveError::InvalidRoot)?;
    let index = unique_index(fields, "Data")?.ok_or(SaveError::MissingField("Data"))?;
    compound_fields(&fields[index].1, SaveError::InvalidData)
}

/// Return the value of the unique named field in a compound field list.
pub fn compound_field<'a>(
    fields: &'a [(String, Tag)],
    name: &'static str,
) -> Result<&'a Tag, SaveError> {
    let index = unique_index(fields, name)?.ok_or(SaveError::MissingField(name))?;
    Ok(&fields[index].1)
}

/// Apply the eleven native `to.a` fields to an existing chunk root while
/// preserving every unknown root and `Level` tag (the behaviour of the
/// existing `chunk_edit` pipeline). Fields already present must be unique;
/// missing fields are appended in native insertion order. When the source
/// tree carries unknown tags the result intentionally differs from the fresh
/// native tree of [`native_chunk_root`], which drops them.
pub fn with_native_chunk_fields(
    root: &NamedTag,
    state: &NativeChunkState<'_>,
) -> Result<NamedTag, SaveError> {
    let root_fields = compound_fields(&root.value, SaveError::InvalidRoot)?;
    let level_index =
        unique_index(root_fields, "Level")?.ok_or(SaveError::MissingField("Level"))?;
    let level_fields = compound_fields(&root_fields[level_index].1, SaveError::InvalidLevel)?;
    // Validate uniqueness of the native fields before building anything.
    for name in [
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
    ] {
        unique_index(level_fields, name)?;
    }
    let Tag::Compound(native_fields) = native_level_tag(state)? else {
        unreachable!("native_level_tag builds a compound")
    };
    let mut updated_level = level_fields.to_vec();
    for (name, value) in native_fields {
        // Duplicates were rejected above and the native names are distinct,
        // so a plain position search is exact here.
        if let Some(index) = updated_level.iter().position(|(key, _)| *key == name) {
            updated_level[index].1 = value;
        } else {
            updated_level.push((name, value));
        }
    }
    let mut updated_root = root.clone();
    let Tag::Compound(updated_root_fields) = &mut updated_root.value else {
        unreachable!("root compound checked above")
    };
    updated_root_fields[level_index].1 = Tag::Compound(updated_level);
    Ok(updated_root)
}

/// Bounded level metadata written by native `ei.a(List)` / `mx.a(ei, List)`.
/// `None` leaves the corresponding `Data` field untouched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LevelMetadataUpdate {
    pub last_played: Option<i64>,
    pub size_on_disk: Option<i64>,
    pub version: Option<i32>,
}

/// Apply native level metadata policy to a preserved level root: `mx` stamps
/// [`NATIVE_LEVEL_VERSION`], `ei` writes `SizeOnDisk` first and then
/// `LastPlayed` from the supplied explicit value (native code uses the
/// current time; callers pass the deterministic value). Existing fields must
/// have the native types; missing fields are appended in that order.
pub fn with_level_metadata(
    root: &NamedTag,
    update: &LevelMetadataUpdate,
) -> Result<NamedTag, SaveError> {
    let root_fields = compound_fields(&root.value, SaveError::InvalidRoot)?;
    let data_index = unique_index(root_fields, "Data")?.ok_or(SaveError::MissingField("Data"))?;
    let data_fields = compound_fields(&root_fields[data_index].1, SaveError::InvalidData)?.to_vec();

    let mut updated_data = data_fields;
    let mut set_long = |name: &'static str, value: Option<i64>| -> Result<(), SaveError> {
        if let Some(value) = value {
            set_field(&mut updated_data, name, Tag::Long(value), |tag| {
                matches!(tag, Tag::Long(_))
            })?;
        }
        Ok(())
    };
    set_long("SizeOnDisk", update.size_on_disk)?;
    set_long("LastPlayed", update.last_played)?;
    if let Some(version) = update.version {
        set_field(&mut updated_data, "version", Tag::Int(version), |tag| {
            matches!(tag, Tag::Int(_))
        })?;
    }

    let mut updated_root = root.clone();
    let Tag::Compound(updated_root_fields) = &mut updated_root.value else {
        unreachable!("root compound checked above")
    };
    updated_root_fields[data_index].1 = Tag::Compound(updated_data);
    Ok(updated_root)
}

/// Native `SizeOnDisk` policy: source value plus the `qj` allocation delta
/// reported by the chunk writes that preceded the level write.
pub fn size_on_disk_with_allocation(
    source: i64,
    allocation_delta_bytes: u64,
) -> Result<i64, SaveError> {
    let delta = i64::try_from(allocation_delta_bytes)
        .map_err(|_| SaveError::LimitExceeded("SizeOnDisk"))?;
    source
        .checked_add(delta)
        .ok_or(SaveError::LimitExceeded("SizeOnDisk"))
}

fn set_field(
    fields: &mut Vec<(String, Tag)>,
    name: &'static str,
    value: Tag,
    valid_existing: impl Fn(&Tag) -> bool,
) -> Result<(), SaveError> {
    match unique_index(fields, name)? {
        Some(index) => {
            if !valid_existing(&fields[index].1) {
                return Err(SaveError::InvalidFieldType(name));
            }
            fields[index].1 = value;
            Ok(())
        }
        None => {
            fields.push((name.into(), value));
            Ok(())
        }
    }
}

/// One main-inventory entry (slots 0-35) in native `iz` field terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupportedInventoryEntry {
    pub slot: i8,
    pub id: u16,
    pub count: i8,
    pub damage: i16,
}

/// Bounded supported player fields. This is deliberately not the full native
/// `gs.d` writer: unknown player fields (including `Score`, which native
/// drops) are retained opaquely, and armor entries are preserved untouched.
#[derive(Debug, Clone, PartialEq)]
pub struct SupportedPlayerFields {
    pub pos: [f64; 3],
    pub health: i16,
    pub air: i16,
    pub fire: i16,
    pub inventory: Vec<SupportedInventoryEntry>,
}

fn inventory_entry_tag(entry: &SupportedInventoryEntry) -> Tag {
    // Native `iz.a(nu)` insertion order: Slot, id, Count, Damage. The id is
    // written as a Java short, so values above i16::MAX wrap bit-exactly.
    Tag::Compound(vec![
        ("Slot".into(), Tag::Byte(entry.slot)),
        ("id".into(), Tag::Short(entry.id as i16)),
        ("Count".into(), Tag::Byte(entry.count)),
        ("Damage".into(), Tag::Short(entry.damage)),
    ])
}

/// Apply the bounded supported player fields to a preserved level root,
/// replacing main inventory slots 0-35 with `fields.inventory` and retaining
/// armor/other-slot entries and all unknown player fields. The input tree is
/// never mutated; any malformed path returns an error without a result.
pub fn with_supported_player_fields(
    root: &NamedTag,
    fields: &SupportedPlayerFields,
) -> Result<NamedTag, SaveError> {
    if fields.pos.iter().any(|value| !value.is_finite()) {
        return Err(SaveError::InvalidArgument("non-finite Pos"));
    }
    let mut seen_slots = [false; 36];
    for entry in &fields.inventory {
        if !(0..36).contains(&entry.slot) {
            return Err(SaveError::InvalidArgument("inventory slot outside 0..36"));
        }
        let slot = entry.slot as usize;
        if seen_slots[slot] {
            return Err(SaveError::DuplicateField("Inventory"));
        }
        seen_slots[slot] = true;
    }

    let root_fields = compound_fields(&root.value, SaveError::InvalidRoot)?;
    let data_index = unique_index(root_fields, "Data")?.ok_or(SaveError::MissingField("Data"))?;
    let data_fields = compound_fields(&root_fields[data_index].1, SaveError::InvalidData)?;
    let player_index =
        unique_index(data_fields, "Player")?.ok_or(SaveError::MissingField("Player"))?;
    let player_fields =
        compound_fields(&data_fields[player_index].1, SaveError::InvalidPlayer)?.to_vec();

    // Validate and collect preserved non-main inventory entries first, so a
    // malformed existing inventory cannot produce a partial result.
    let mut preserved: Vec<Tag> = Vec::new();
    if let Some(index) = unique_index(&player_fields, "Inventory")? {
        let Tag::List { values, .. } = &player_fields[index].1 else {
            return Err(SaveError::InvalidFieldType("Inventory"));
        };
        let mut seen_existing = [false; 36];
        for entry in values {
            let entry_fields = compound_fields(entry, SaveError::InvalidList("Inventory"))?;
            let slot_tag = compound_field(entry_fields, "Slot")?;
            let Tag::Byte(slot) = slot_tag else {
                return Err(SaveError::InvalidFieldType("Slot"));
            };
            if (0..36).contains(slot) {
                let slot = *slot as usize;
                if seen_existing[slot] {
                    return Err(SaveError::DuplicateField("Inventory"));
                }
                seen_existing[slot] = true;
            } else {
                preserved.push(entry.clone());
            }
        }
    }

    let mut sorted_inventory = fields.inventory.clone();
    sorted_inventory.sort_by_key(|entry| entry.slot);
    let mut new_entries: Vec<Tag> = sorted_inventory.iter().map(inventory_entry_tag).collect();
    new_entries.extend(preserved);
    let inventory_tag = if new_entries.is_empty() {
        Tag::List {
            element_type: TagType::Byte,
            values: Vec::new(),
        }
    } else {
        Tag::List {
            element_type: TagType::Compound,
            values: new_entries,
        }
    };

    let mut updated_player = player_fields;
    set_field(
        &mut updated_player,
        "Pos",
        Tag::List {
            element_type: TagType::Double,
            values: fields.pos.into_iter().map(Tag::Double).collect(),
        },
        |tag| matches!(tag, Tag::List { element_type: TagType::Double, values } if values.len() == 3 && values.iter().all(|value| matches!(value, Tag::Double(_)))),
    )?;
    set_field(
        &mut updated_player,
        "Health",
        Tag::Short(fields.health),
        |tag| matches!(tag, Tag::Short(_)),
    )?;
    set_field(&mut updated_player, "Air", Tag::Short(fields.air), |tag| {
        matches!(tag, Tag::Short(_))
    })?;
    set_field(
        &mut updated_player,
        "Fire",
        Tag::Short(fields.fire),
        |tag| matches!(tag, Tag::Short(_)),
    )?;
    set_field(&mut updated_player, "Inventory", inventory_tag, |tag| {
        matches!(tag, Tag::List { .. })
    })?;

    let mut updated_data = data_fields.to_vec();
    updated_data[player_index].1 = Tag::Compound(updated_player);
    let mut updated_root = root.clone();
    let Tag::Compound(updated_root_fields) = &mut updated_root.value else {
        unreachable!("root compound checked above")
    };
    updated_root_fields[data_index].1 = Tag::Compound(updated_data);
    Ok(updated_root)
}

/// Encode an NBT root and gzip it the way native `as.a(nu, OutputStream)`
/// writes `level.dat`. Compressed bytes differ from Java; compare the
/// decompressed canonical projections instead.
pub fn gzip_nbt(root: &NamedTag) -> Result<Vec<u8>, SaveError> {
    let raw = nbt::write_named(root, Limits::default())?;
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(&raw)
        .map_err(|_| SaveError::LimitExceeded("gzip level"))?;
    encoder
        .finish()
        .map_err(|_| SaveError::LimitExceeded("gzip level"))
}

/// Decompress a gzip level payload with an explicit output bound.
pub fn gunzip_level(bytes: &[u8], max_decompressed: usize) -> Result<Vec<u8>, SaveError> {
    use std::io::Read;
    let decoder = flate2::read::GzDecoder::new(bytes);
    let cap = max_decompressed
        .checked_add(1)
        .ok_or(SaveError::LimitExceeded("level decompressed"))?;
    let mut output = Vec::new();
    decoder
        .take(cap as u64)
        .read_to_end(&mut output)
        .map_err(|_| SaveError::Region(RegionError::Decompression))?;
    if output.len() > max_decompressed {
        return Err(SaveError::LimitExceeded("level decompressed"));
    }
    Ok(output)
}

/// Parse and gzip-decode a complete level root, requiring exact consumption.
pub fn read_level_root(gzip_bytes: &[u8]) -> Result<NamedTag, SaveError> {
    let raw = gunzip_level(gzip_bytes, Limits::default().max_total_payload)?;
    let (root, consumed) = nbt::read_named(&raw, Limits::default())?;
    if consumed != raw.len() {
        return Err(SaveError::LimitExceeded("level NBT trailing bytes"));
    }
    if !root.name.is_empty() {
        return Err(SaveError::InvalidRoot);
    }
    level_data_fields(&root)?;
    Ok(root)
}

fn modified_utf8(value: &str) -> Vec<u8> {
    let mut output = Vec::new();
    for unit in value.encode_utf16() {
        match unit {
            0x0001..=0x007f => output.push(unit as u8),
            0x0000..=0x07ff => {
                output.push((0xc0 | (unit >> 6)) as u8);
                output.push((0x80 | (unit & 0x3f)) as u8);
            }
            _ => {
                output.push((0xe0 | (unit >> 12)) as u8);
                output.push((0x80 | ((unit >> 6) & 0x3f)) as u8);
                output.push((0x80 | (unit & 0x3f)) as u8);
            }
        }
    }
    output
}

fn hex_bytes(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push_str(&format!("{byte:02x}"));
    }
    output
}

/// Canonical typed encoding of one NBT tag, byte-for-byte the projection the
/// SAVE-001 Python comparator (`tag_canon`) hashes: numeric scalars in
/// decimal, floats/doubles as raw IEEE bits, compound keys sorted by their
/// modified-UTF-8 bytes, list element types retained.
pub fn tag_canon(tag: &Tag) -> Result<String, SaveError> {
    canon(tag, 0)
}

fn canon(tag: &Tag, depth: usize) -> Result<String, SaveError> {
    if depth > 512 {
        return Err(SaveError::LimitExceeded("canonical depth"));
    }
    Ok(match tag {
        Tag::End => "0:".to_owned(),
        Tag::Byte(value) => format!("1:{value}"),
        Tag::Short(value) => format!("2:{value}"),
        Tag::Int(value) => format!("3:{value}"),
        Tag::Long(value) => format!("4:{value}"),
        Tag::Float(value) => format!("5:{:08x}", value.to_bits()),
        Tag::Double(value) => format!("6:{:016x}", value.to_bits()),
        Tag::ByteArray(values) => {
            let bytes: Vec<u8> = values.iter().map(|value| *value as u8).collect();
            format!("7:{}", hex_bytes(&bytes))
        }
        Tag::String(value) => format!("8:{}", hex_bytes(&modified_utf8(value))),
        Tag::List {
            element_type,
            values,
        } => {
            let mut parts = Vec::with_capacity(values.len());
            for value in values {
                parts.push(canon(value, depth + 1)?);
            }
            format!("9:{}[{}]", *element_type as u8, parts.join(","))
        }
        Tag::Compound(fields) => {
            let mut entries: Vec<(Vec<u8>, &Tag)> = Vec::with_capacity(fields.len());
            for (name, value) in fields {
                let key = modified_utf8(name);
                if entries.iter().any(|(existing, _)| *existing == key) {
                    return Err(SaveError::DuplicateCanonicalField);
                }
                entries.push((key, value));
            }
            entries.sort_by(|left, right| left.0.cmp(&right.0));
            let mut parts = Vec::with_capacity(entries.len());
            for (key, value) in entries {
                parts.push(format!("{}={}", hex_bytes(&key), canon(value, depth + 1)?));
            }
            format!("10{{{}}}", parts.join(","))
        }
        Tag::IntArray(values) => {
            let parts: Vec<String> = values.iter().map(ToString::to_string).collect();
            format!("11[{}]", parts.join(","))
        }
    })
}

/// SHA-256 hex digest (FIPS 180-4), implemented locally so canonical
/// comparison hashes need no extra crate dependency in `beta-core`.
/// Test vectors in this module and in `tests/save_core.rs` (checked against
/// the `sha2` crate there) pin the implementation.
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    let digest = sha256_digest(data);
    hex_bytes(&digest)
}

fn sha256_digest(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());

    for block in message.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (index, word) in w.iter_mut().take(16).enumerate() {
            *word = u32::from_be_bytes([
                block[index * 4],
                block[index * 4 + 1],
                block[index * 4 + 2],
                block[index * 4 + 3],
            ]);
        }
        for index in 16..64 {
            let s0 = w[index - 15].rotate_right(7)
                ^ w[index - 15].rotate_right(18)
                ^ (w[index - 15] >> 3);
            let s1 = w[index - 2].rotate_right(17)
                ^ w[index - 2].rotate_right(19)
                ^ (w[index - 2] >> 10);
            w[index] = w[index - 16]
                .wrapping_add(s0)
                .wrapping_add(w[index - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for index in 0..64 {
            let sum1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choose = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(sum1)
                .wrapping_add(choose)
                .wrapping_add(K[index])
                .wrapping_add(w[index]);
            let sum0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = sum0.wrapping_add(majority);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        state = [
            state[0].wrapping_add(a),
            state[1].wrapping_add(b),
            state[2].wrapping_add(c),
            state[3].wrapping_add(d),
            state[4].wrapping_add(e),
            state[5].wrapping_add(f),
            state[6].wrapping_add(g),
            state[7].wrapping_add(h),
        ];
    }
    let mut digest = [0u8; 32];
    for (index, word) in state.iter().enumerate() {
        digest[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

/// Canonical `level.dat` projection hash: typed `Data` fields excluding
/// `Player`, `LastPlayed` and `SizeOnDisk`, exactly as the Python
/// `level_known_hash` comparator computes it.
pub fn level_known_sha256(data_fields: &[(String, Tag)]) -> Result<String, SaveError> {
    let projected: Vec<(String, Tag)> = data_fields
        .iter()
        .filter(|(name, _)| name != "Player" && name != "LastPlayed" && name != "SizeOnDisk")
        .cloned()
        .collect();
    Ok(sha256_hex(tag_canon(&Tag::Compound(projected))?.as_bytes()))
}

/// Canonical supported-player hash: raw `Pos` double bits, `Health`/`Air`/
/// `Fire`, and main inventory slots 0-35 canonical by slot, exactly as the
/// Python `player_supported_hash` comparator computes it. Armor and other
/// slots are opaque and excluded.
pub fn player_supported_sha256(player_fields: &[(String, Tag)]) -> Result<String, SaveError> {
    Ok(sha256_hex(
        player_supported_canon(player_fields)?.as_bytes(),
    ))
}

/// Canonical text hashed by [`player_supported_sha256`].
pub fn player_supported_canon(player_fields: &[(String, Tag)]) -> Result<String, SaveError> {
    let Tag::List {
        element_type: TagType::Double,
        values: pos_values,
    } = compound_field(player_fields, "Pos")?
    else {
        return Err(SaveError::InvalidFieldType("Pos"));
    };
    if pos_values.len() != 3 {
        return Err(SaveError::InvalidFieldType("Pos"));
    }
    let mut pos_bits = [[0u8; 8]; 3];
    for (slot, tag) in pos_bits.iter_mut().zip(pos_values.iter()) {
        let Tag::Double(value) = tag else {
            return Err(SaveError::InvalidFieldType("Pos"));
        };
        *slot = value.to_bits().to_be_bytes();
    }

    let short_field = |name: &'static str| -> Result<i16, SaveError> {
        match compound_field(player_fields, name)? {
            Tag::Short(value) => Ok(*value),
            _ => Err(SaveError::InvalidFieldType(name)),
        }
    };
    let health = short_field("Health")?;
    let air = short_field("Air")?;
    let fire = short_field("Fire")?;

    let Tag::List {
        element_type,
        values: entries,
    } = compound_field(player_fields, "Inventory")?
    else {
        return Err(SaveError::InvalidFieldType("Inventory"));
    };
    if !entries.is_empty() && *element_type != TagType::Compound {
        return Err(SaveError::InvalidFieldType("Inventory"));
    }
    let mut main_entries: Vec<(i8, i16, i8, i16)> = Vec::new();
    let mut seen = [false; 36];
    for entry in entries {
        let fields = compound_fields(entry, SaveError::InvalidList("Inventory"))?;
        let slot = match compound_field(fields, "Slot")? {
            Tag::Byte(value) => *value,
            _ => return Err(SaveError::InvalidFieldType("Slot")),
        };
        if !(0..36).contains(&slot) {
            continue;
        }
        if seen[slot as usize] {
            return Err(SaveError::DuplicateField("Inventory"));
        }
        seen[slot as usize] = true;
        let id = match compound_field(fields, "id")? {
            Tag::Short(value) => *value,
            _ => return Err(SaveError::InvalidFieldType("id")),
        };
        let count = match compound_field(fields, "Count")? {
            Tag::Byte(value) => *value,
            _ => return Err(SaveError::InvalidFieldType("Count")),
        };
        let damage = match compound_field(fields, "Damage")? {
            Tag::Short(value) => *value,
            _ => return Err(SaveError::InvalidFieldType("Damage")),
        };
        main_entries.push((slot, id, count, damage));
    }
    main_entries.sort();

    let pos_text = pos_bits
        .iter()
        .map(|bits| hex_bytes(bits))
        .collect::<Vec<_>>()
        .join(",");
    let inventory_text = main_entries
        .iter()
        .map(|(slot, id, count, damage)| format!("{slot},{id},{count},{damage}"))
        .collect::<Vec<_>>()
        .join(";");
    Ok(format!(
        "pos={pos_text}|health={health}|air={air}|fire={fire}|inv={inventory_text}"
    ))
}

struct ByteScanner<'a> {
    data: &'a [u8],
    offset: usize,
}

impl<'a> ByteScanner<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], SaveError> {
        let end = self
            .offset
            .checked_add(count)
            .ok_or(SaveError::LimitExceeded("NBT scan"))?;
        let bytes = self
            .data
            .get(self.offset..end)
            .ok_or(SaveError::LimitExceeded("NBT scan"))?;
        self.offset = end;
        Ok(bytes)
    }

    fn byte(&mut self) -> Result<u8, SaveError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<usize, SaveError> {
        let bytes = self.take(2)?;
        Ok(usize::from(u16::from_be_bytes([bytes[0], bytes[1]])))
    }

    fn i32(&mut self) -> Result<i32, SaveError> {
        let bytes = self.take(4)?;
        Ok(i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn skip_payload(&mut self, kind: u8, depth: usize) -> Result<(), SaveError> {
        if depth > 512 {
            return Err(SaveError::LimitExceeded("NBT scan depth"));
        }
        match kind {
            1 => {
                self.take(1)?;
            }
            2 => {
                self.take(2)?;
            }
            3 | 5 => {
                self.take(4)?;
            }
            4 | 6 => {
                self.take(8)?;
            }
            7 => {
                let len = self.i32()?;
                if len < 0 {
                    return Err(SaveError::InvalidArgument("negative byte-array length"));
                }
                self.take(len as usize)?;
            }
            8 => {
                let len = self.u16()?;
                self.take(len)?;
            }
            9 => {
                let element = self.byte()?;
                let len = self.i32()?;
                if len < 0 || element > 11 || (element == 0 && len != 0) {
                    return Err(SaveError::InvalidArgument("invalid NBT list header"));
                }
                for _ in 0..len {
                    self.skip_payload(element, depth + 1)?;
                }
            }
            10 => loop {
                let child = self.byte()?;
                if child == 0 {
                    break;
                }
                let name_len = self.u16()?;
                self.take(name_len)?;
                self.skip_payload(child, depth + 1)?;
            },
            11 => {
                let len = self.i32()?;
                if len < 0 {
                    return Err(SaveError::InvalidArgument("negative int-array length"));
                }
                let bytes = (len as usize)
                    .checked_mul(4)
                    .ok_or(SaveError::LimitExceeded("NBT scan"))?;
                self.take(bytes)?;
            }
            _ => return Err(SaveError::InvalidArgument("unknown NBT tag type")),
        }
        Ok(())
    }
}

/// Extract the exact `Level` tag bytes (type, name and payload) from a
/// decompressed region record, mirroring the Python `level_tag_bytes`
/// comparator: an unnamed compound root whose first field is `Level`,
/// followed by the root End byte and nothing else.
pub fn level_tag_bytes(record: &[u8]) -> Result<&[u8], SaveError> {
    let mut scanner = ByteScanner {
        data: record,
        offset: 0,
    };
    if scanner.byte()? != 10 {
        return Err(SaveError::InvalidRoot);
    }
    let root_name_len = scanner.u16()?;
    scanner.take(root_name_len)?;
    if root_name_len != 0 {
        return Err(SaveError::InvalidRoot);
    }
    let start = scanner.offset;
    if scanner.byte()? != 10 {
        return Err(SaveError::InvalidLevel);
    }
    let name_len = scanner.u16()?;
    if scanner.take(name_len)? != b"Level" {
        return Err(SaveError::InvalidLevel);
    }
    scanner.skip_payload(10, 0)?;
    let end = scanner.offset;
    if scanner.byte()? != 0 || scanner.offset != record.len() {
        return Err(SaveError::InvalidArgument("trailing bytes after Level tag"));
    }
    Ok(&record[start..end])
}

/// Logical region projection used by the SAVE-001 comparator: hashes of the
/// decompressed target record, its exact Level tag and every other occupied
/// slot. Offsets, sector counts, timestamps and compressed bytes are excluded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionProjection {
    pub target_slot: usize,
    pub target_nbt_sha256: String,
    pub target_level_sha256: String,
    pub other_slots_sha256: String,
    pub target_decompressed_len: usize,
    pub occupied_slots: usize,
}

/// Compute the logical region projection for `target_slot`.
pub fn region_projection(
    region_bytes: &[u8],
    target_slot: usize,
    limits: RegionLimits,
) -> Result<RegionProjection, SaveError> {
    if target_slot >= 1024 {
        return Err(SaveError::InvalidArgument("region slot outside 0..1024"));
    }
    let region = RegionFile::open(region_bytes, limits)?;
    let mut occupied = 0usize;
    let mut target: Option<(String, String, usize)> = None;
    let mut others: Vec<String> = Vec::new();
    for z in 0..32u8 {
        for x in 0..32u8 {
            let Some(record) = region.read_local(x, z)? else {
                continue;
            };
            occupied += 1;
            let slot = usize::from(x) + usize::from(z) * 32;
            let payload_sha = sha256_hex(&record.nbt);
            if slot == target_slot {
                let level_sha = sha256_hex(level_tag_bytes(&record.nbt)?);
                target = Some((payload_sha, level_sha, record.nbt.len()));
            } else {
                others.push(format!("{slot}:{payload_sha}"));
            }
        }
    }
    let (target_nbt_sha256, target_level_sha256, target_decompressed_len) =
        target.ok_or(SaveError::InvalidArgument("target region slot is absent"))?;
    Ok(RegionProjection {
        target_slot,
        target_nbt_sha256,
        target_level_sha256,
        other_slots_sha256: sha256_hex(others.join(";").as_bytes()),
        target_decompressed_len,
        occupied_slots: occupied,
    })
}

// ---------------------------------------------------------------------------
// SAVE-002: full player/level writers, quit-path policy and projections
// ---------------------------------------------------------------------------

/// One inventory stack as written by native `ix.a(sp)` / `iz.a(nu)`.
///
/// The native writer narrows Java ints: `id` and `Damage` become Short and
/// `Count` becomes Byte. Fields stay `i32` here so the casts are reproduced
/// bit-exactly by [`native_player_tag`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeInventoryStack {
    pub slot: i32,
    pub id: i32,
    pub count: i32,
    pub damage: i32,
}

/// Live player state written by the native `sn.d(nu)` / `ls.b(nu)` /
/// `gs.b(nu)` chain, in the order that chain inserts the fields.
///
/// `pos` is the exact saved NBT unit (the native eye point: `Pos.y` already
/// contains the `1.62` eye offset and `bo == 0`). Inventory entries cover main
/// slots 0-35 and armor slots 100-103; the writer emits main slots in ascending
/// order followed by armor slots, exactly like `ix.a(sp)`.
#[derive(Debug, Clone, PartialEq)]
pub struct NativePlayerState {
    pub pos: [f64; 3],
    pub motion: [f64; 3],
    pub rotation: [f32; 2],
    pub fall_distance: f32,
    pub fire: i32,
    pub air: i32,
    pub on_ground: bool,
    pub health: i32,
    pub hurt_time: i32,
    pub death_time: i32,
    pub attack_time: i32,
    pub inventory: Vec<NativeInventoryStack>,
    pub dimension: i32,
    pub sleeping: bool,
    pub sleep_timer: i32,
    /// `None` omits `SpawnX/Y/Z`, exactly like a null native `br` field.
    pub spawn: Option<[i32; 3]>,
}

fn double_triple(values: [f64; 3]) -> Tag {
    Tag::List {
        element_type: TagType::Double,
        values: values.into_iter().map(Tag::Double).collect(),
    }
}

fn float_pair(values: [f32; 2]) -> Tag {
    Tag::List {
        element_type: TagType::Float,
        values: values.into_iter().map(Tag::Float).collect(),
    }
}

fn native_inventory_stack(slot: i32, stack: &NativeInventoryStack) -> Tag {
    // Native insertion order in `ix.a`/`iz.a`: Slot, id, Count, Damage. The
    // NBT writer then emits Java HashMap order, as the native writer does.
    Tag::Compound(vec![
        ("Slot".into(), Tag::Byte(slot as i8)),
        ("id".into(), Tag::Short(stack.id as i16)),
        ("Count".into(), Tag::Byte(stack.count as i8)),
        ("Damage".into(), Tag::Short(stack.damage as i16)),
    ])
}

/// Build the fresh `Player` compound written by the native `gs.d` chain.
///
/// Fields are inserted in native order (`Pos`, `Motion`, `Rotation`,
/// `FallDistance`, `Fire`, `Air`, `OnGround`, `Health`, `HurtTime`,
/// `DeathTime`, `AttackTime`, `Inventory`, `Dimension`, `Sleeping`,
/// `SleepTimer`, `SpawnX`, `SpawnY`, `SpawnZ`); the NBT writer emits the
/// compound in the same Java HashMap order as the original client.
pub fn native_player_tag(player: &NativePlayerState) -> Result<Tag, SaveError> {
    let mut main: [Option<&NativeInventoryStack>; 36] = [None; 36];
    let mut armor: [Option<&NativeInventoryStack>; 4] = [None; 4];
    for stack in &player.inventory {
        let target = if (0..36).contains(&stack.slot) {
            &mut main[stack.slot as usize]
        } else if (100..104).contains(&stack.slot) {
            &mut armor[(stack.slot - 100) as usize]
        } else {
            return Err(SaveError::InvalidArgument(
                "inventory slot outside 0..36 or 100..104",
            ));
        };
        if target.replace(stack).is_some() {
            return Err(SaveError::DuplicateField("Inventory"));
        }
    }
    let mut stacks = Vec::new();
    for (slot, stack) in main.iter().enumerate() {
        if let Some(stack) = stack {
            stacks.push(native_inventory_stack(slot as i32, stack));
        }
    }
    for (slot, stack) in armor.iter().enumerate() {
        if let Some(stack) = stack {
            stacks.push(native_inventory_stack(100 + slot as i32, stack));
        }
    }
    let inventory = if stacks.is_empty() {
        Tag::List {
            element_type: TagType::Byte,
            values: Vec::new(),
        }
    } else {
        Tag::List {
            element_type: TagType::Compound,
            values: stacks,
        }
    };

    let mut fields = vec![
        ("Pos".into(), double_triple(player.pos)),
        ("Motion".into(), double_triple(player.motion)),
        ("Rotation".into(), float_pair(player.rotation)),
        ("FallDistance".into(), Tag::Float(player.fall_distance)),
        ("Fire".into(), Tag::Short(player.fire as i16)),
        ("Air".into(), Tag::Short(player.air as i16)),
        ("OnGround".into(), Tag::Byte(i8::from(player.on_ground))),
        ("Health".into(), Tag::Short(player.health as i16)),
        ("HurtTime".into(), Tag::Short(player.hurt_time as i16)),
        ("DeathTime".into(), Tag::Short(player.death_time as i16)),
        ("AttackTime".into(), Tag::Short(player.attack_time as i16)),
        ("Inventory".into(), inventory),
        ("Dimension".into(), Tag::Int(player.dimension)),
        ("Sleeping".into(), Tag::Byte(i8::from(player.sleeping))),
        ("SleepTimer".into(), Tag::Short(player.sleep_timer as i16)),
    ];
    if let Some([x, y, z]) = player.spawn {
        fields.push(("SpawnX".into(), Tag::Int(x)));
        fields.push(("SpawnY".into(), Tag::Int(y)));
        fields.push(("SpawnZ".into(), Tag::Int(z)));
    }
    Ok(Tag::Compound(fields))
}

/// Encode the named `Player` tag exactly as it appears inside `Data`.
pub fn native_player_nbt(player: &NativePlayerState) -> Result<Vec<u8>, SaveError> {
    let root = NamedTag {
        name: "Player".into(),
        value: native_player_tag(player)?,
    };
    Ok(nbt::write_named(&root, Limits::default())?)
}

/// SHA-256 of one named tag encoded exactly as `Data.<name>` (type, name and
/// payload), matching the Python `tag_bytes` projection.
pub fn named_tag_sha256(name: &str, tag: &Tag) -> Result<String, SaveError> {
    let root = NamedTag {
        name: name.to_owned(),
        value: tag.clone(),
    };
    Ok(sha256_hex(&nbt::write_named(&root, Limits::default())?))
}

/// SHA-256 of the exact decompressed `Data.Player` tag bytes.
pub fn player_nbt_sha256(player: &NativePlayerState) -> Result<String, SaveError> {
    named_tag_sha256("Player", &native_player_tag(player)?)
}

/// Typed `Data` fields written by native `ei.a(List)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeLevelState {
    pub random_seed: i64,
    pub spawn: [i32; 3],
    pub time: i64,
    pub size_on_disk: i64,
    pub last_played: i64,
    pub level_name: String,
    pub version: i32,
    pub rain_time: i32,
    pub raining: bool,
    pub thunder_time: i32,
    pub thundering: bool,
}

fn scalar_or_default<T: ScalarDefault>(
    fields: &[(String, Tag)],
    name: &'static str,
) -> Result<T, SaveError> {
    match unique_index(fields, name)? {
        None => Ok(T::default()),
        Some(index) => T::from_tag(&fields[index].1),
    }
}

trait ScalarDefault: Sized {
    fn from_tag(tag: &Tag) -> Result<Self, SaveError>;
    fn default() -> Self;
}

macro_rules! scalar_default {
    ($type:ty, $variant:ident, $default:expr) => {
        impl ScalarDefault for $type {
            fn from_tag(tag: &Tag) -> Result<Self, SaveError> {
                if let Tag::$variant(value) = tag {
                    Ok(*value)
                } else {
                    Err(SaveError::InvalidFieldType(stringify!($variant)))
                }
            }
            fn default() -> Self {
                $default
            }
        }
    };
}

scalar_default!(i64, Long, 0);
scalar_default!(i32, Int, 0);

impl ScalarDefault for bool {
    fn from_tag(tag: &Tag) -> Result<Self, SaveError> {
        if let Tag::Byte(value) = tag {
            Ok(*value != 0)
        } else {
            Err(SaveError::InvalidFieldType("bool"))
        }
    }
    fn default() -> Self {
        false
    }
}

impl ScalarDefault for String {
    fn from_tag(tag: &Tag) -> Result<Self, SaveError> {
        if let Tag::String(value) = tag {
            Ok(value.clone())
        } else {
            Err(SaveError::InvalidFieldType("String"))
        }
    }
    fn default() -> Self {
        String::new()
    }
}

impl NativeLevelState {
    /// Read the typed `ei` fields from a `Data` compound field list.
    ///
    /// Missing fields get the native `nu` accessor defaults (0/false/empty);
    /// a present field of the wrong NBT type is an error, matching the native
    /// `ClassCastException` the accessor would throw.
    pub fn from_data_fields(fields: &[(String, Tag)]) -> Result<Self, SaveError> {
        Ok(Self {
            random_seed: scalar_or_default(fields, "RandomSeed")?,
            spawn: [
                scalar_or_default(fields, "SpawnX")?,
                scalar_or_default(fields, "SpawnY")?,
                scalar_or_default(fields, "SpawnZ")?,
            ],
            time: scalar_or_default(fields, "Time")?,
            size_on_disk: scalar_or_default(fields, "SizeOnDisk")?,
            last_played: scalar_or_default(fields, "LastPlayed")?,
            level_name: scalar_or_default(fields, "LevelName")?,
            version: scalar_or_default(fields, "version")?,
            rain_time: scalar_or_default(fields, "rainTime")?,
            raining: scalar_or_default(fields, "raining")?,
            thunder_time: scalar_or_default(fields, "thunderTime")?,
            thundering: scalar_or_default(fields, "thundering")?,
        })
    }

    /// Build the fresh `Data` compound of native `ei.a(nu, nu)`.
    pub fn data_tag(&self, player: Option<&Tag>) -> Tag {
        let mut fields = vec![
            ("RandomSeed".into(), Tag::Long(self.random_seed)),
            ("SpawnX".into(), Tag::Int(self.spawn[0])),
            ("SpawnY".into(), Tag::Int(self.spawn[1])),
            ("SpawnZ".into(), Tag::Int(self.spawn[2])),
            ("Time".into(), Tag::Long(self.time)),
            ("SizeOnDisk".into(), Tag::Long(self.size_on_disk)),
            ("LastPlayed".into(), Tag::Long(self.last_played)),
            ("LevelName".into(), Tag::String(self.level_name.clone())),
            ("version".into(), Tag::Int(self.version)),
            ("rainTime".into(), Tag::Int(self.rain_time)),
            ("raining".into(), Tag::Byte(i8::from(self.raining))),
            ("thunderTime".into(), Tag::Int(self.thunder_time)),
            ("thundering".into(), Tag::Byte(i8::from(self.thundering))),
        ];
        if let Some(player) = player {
            fields.push(("Player".into(), player.clone()));
        }
        Tag::Compound(fields)
    }

    /// Unnamed `{Data: ...}` level root written by native `fm.a`.
    pub fn root(&self, player: Option<&Tag>) -> NamedTag {
        NamedTag {
            name: String::new(),
            value: Tag::Compound(vec![("Data".into(), self.data_tag(player))]),
        }
    }
}

/// Gzip-encode a full level root the way native `as.a(nu, OutputStream)` does.
pub fn native_level_gzip(
    level: &NativeLevelState,
    player: Option<&Tag>,
) -> Result<Vec<u8>, SaveError> {
    gzip_nbt(&level.root(player))
}

// ---------------------------------------------------------------------------
// Quit-path dirty policy (`lm.a(Z)`, `fd.a(int)`, `kx.a(Z, yb)`)

/// Native entity re-save interval in world ticks (`lm.a(false)` uses 600).
pub const NATIVE_ENTITY_RESAVE_TICKS: i64 = 600;

/// The native `lm` save-relevant flags: `o` dirty, `q` entity flag, `r` last
/// save time, `p` save-disabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeChunkSaveState {
    pub dirty: bool,
    pub entity_dirty: bool,
    pub last_save: i64,
    pub save_disabled: bool,
}

/// Native `lm.a(boolean all)` exactly: `all` is the full-save mode, `time` is
/// `fd.t()`.
#[must_use]
pub fn native_chunk_needs_save(state: NativeChunkSaveState, time: i64, save_all: bool) -> bool {
    if state.save_disabled {
        return false;
    }
    if save_all {
        if state.entity_dirty && time != state.last_save {
            return true;
        }
    } else if state.entity_dirty
        && time >= state.last_save.saturating_add(NATIVE_ENTITY_RESAVE_TICKS)
    {
        return true;
    }
    state.dirty
}

/// One `fd.a(int)` call of the quit loop: the first call writes `level.dat`,
/// then `kx.a(false, null)` saves at most two dirty chunks in native local-slot
/// order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeQuitCall {
    pub write_level: bool,
    pub saved: Vec<usize>,
}

/// Replay `while (!fd.a(i++)) {}` over the given 1024-slot table without any
/// I/O. Slot order is the native `f[(cx & 31) + 32 * (cz & 31)]` order.
#[must_use]
pub fn native_quit_plan(slots: &[Option<NativeChunkSaveState>], time: i64) -> Vec<NativeQuitCall> {
    let mut states: Vec<Option<NativeChunkSaveState>> = slots.to_vec();
    let mut calls = Vec::new();
    let mut index = 0i64;
    loop {
        let mut saved = Vec::new();
        for (slot, state) in states.iter_mut().enumerate() {
            let Some(state) = state else { continue };
            if !native_chunk_needs_save(*state, time, false) {
                continue;
            }
            state.last_save = time;
            state.dirty = false;
            saved.push(slot);
            if saved.len() == 2 {
                break;
            }
        }
        let finished = saved.len() < 2;
        calls.push(NativeQuitCall {
            write_level: index == 0,
            saved,
        });
        index += 1;
        if finished {
            return calls;
        }
    }
}

// ---------------------------------------------------------------------------
// Canonical full-save projections

/// Per-chunk canonical projection of one saved world, matching
/// `save_full_corpus.chunks_projection`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveFullChunkProjection {
    pub sha256: String,
    pub entries: Vec<String>,
    pub present: usize,
    pub absent: usize,
    pub entity_chunks: usize,
}

/// Per-region logical projection of one saved world, matching
/// `save_full_corpus.regions_projection`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveFullRegionProjection {
    pub sha256: String,
    pub lines: Vec<String>,
}

fn list_items(tag: Option<&Tag>) -> Result<(TagType, Vec<Tag>), SaveError> {
    match tag {
        None => Ok((TagType::End, Vec::new())),
        Some(Tag::List {
            element_type,
            values,
        }) => Ok((*element_type, values.clone())),
        Some(_) => Err(SaveError::InvalidFieldType("list")),
    }
}

fn multiset_sha256(items: &[Tag]) -> Result<String, SaveError> {
    let mut canon = Vec::with_capacity(items.len());
    for item in items {
        if !matches!(item, Tag::Compound(_)) {
            return Err(SaveError::InvalidList("multiset"));
        }
        canon.push(tag_canon(item)?);
    }
    canon.sort();
    Ok(sha256_hex(canon.join("\n").as_bytes()))
}

/// Canonical projection of one decompressed chunk record: exact `Level` bytes,
/// or the normalized Level plus entity/tile multisets when the chunk carries
/// entities. Absent chunks are handled by [`chunks_projection`].
pub fn chunk_projection(record: &[u8]) -> Result<String, SaveError> {
    let level_bytes = level_tag_bytes(record)?;
    let (root, consumed) = nbt::read_named(record, Limits::default())?;
    if consumed != record.len() {
        return Err(SaveError::InvalidArgument("trailing bytes in chunk record"));
    }
    let root_fields = compound_fields(&root.value, SaveError::InvalidRoot)?;
    let level_index =
        unique_index(root_fields, "Level")?.ok_or(SaveError::MissingField("Level"))?;
    let fields = compound_fields(&root_fields[level_index].1, SaveError::InvalidLevel)?;

    let (entity_element, entities) =
        list_items(unique_index(fields, "Entities")?.map(|index| &fields[index].1))?;
    let (tile_element, tiles) =
        list_items(unique_index(fields, "TileEntities")?.map(|index| &fields[index].1))?;
    if entities.is_empty() && tiles.is_empty() {
        return Ok(format!("exact:{}", sha256_hex(level_bytes)));
    }

    let mut normalized: Vec<(String, Tag)> = fields.to_vec();
    for (name, element) in [("Entities", entity_element), ("TileEntities", tile_element)] {
        let value = Tag::List {
            element_type: element,
            values: Vec::new(),
        };
        match normalized.iter_mut().find(|(key, _)| key == name) {
            Some(field) => field.1 = value,
            None => normalized.push((name.to_owned(), value)),
        }
    }
    Ok(format!(
        "normalized:{}:e={}:t={}",
        sha256_hex(tag_canon(&Tag::Compound(normalized))?.as_bytes()),
        multiset_sha256(&entities)?,
        multiset_sha256(&tiles)?
    ))
}

/// SHA-256 of the sorted `cx,cz:<projection>` lines for the 25-chunk scene.
///
/// Entries are ordered like the Python comparator: by `cz` then `cx`. A
/// missing region file or slot is `absent`.
pub fn chunks_projection<'a>(
    chunks: impl IntoIterator<Item = (i32, i32, Option<&'a [u8]>)>,
) -> Result<SaveFullChunkProjection, SaveError> {
    let mut input: Vec<(i32, i32, Option<&[u8]>)> = chunks.into_iter().collect();
    input.sort_by_key(|(cx, cz, _)| (*cz, *cx));
    let mut entries = Vec::with_capacity(input.len());
    let mut present = 0;
    let mut absent = 0;
    let mut entity_chunks = 0;
    for (cx, cz, record) in input {
        match record {
            None => {
                entries.push(format!("{cx},{cz}:absent"));
                absent += 1;
            }
            Some(record) => {
                let projection = chunk_projection(record)?;
                if projection.starts_with("normalized:") {
                    entity_chunks += 1;
                }
                entries.push(format!("{cx},{cz}:{projection}"));
                present += 1;
            }
        }
    }
    Ok(SaveFullChunkProjection {
        sha256: sha256_hex(entries.join("\n").as_bytes()),
        entries,
        present,
        absent,
        entity_chunks,
    })
}

/// SHA-256 of the sorted `rx,rz:slot:payload_sha256;...` lines for the four
/// regions of the scene. Offsets, sector counts and timestamps are excluded.
pub fn regions_projection<'a>(
    regions: impl IntoIterator<Item = (i32, i32, Option<&'a [u8]>)>,
    limits: RegionLimits,
) -> Result<SaveFullRegionProjection, SaveError> {
    let mut input: Vec<(i32, i32, Option<&[u8]>)> = regions.into_iter().collect();
    input.sort_by_key(|(rx, rz, _)| (*rx, *rz));
    let mut lines = Vec::with_capacity(input.len());
    for (rx, rz, bytes) in input {
        match bytes {
            None => lines.push(format!("{rx},{rz}:absent")),
            Some(bytes) => {
                let region = RegionFile::open(bytes, limits)?;
                let mut body = Vec::new();
                for z in 0..32u8 {
                    for x in 0..32u8 {
                        let Some(record) = region.read_local(x, z)? else {
                            continue;
                        };
                        let slot = usize::from(x) + usize::from(z) * 32;
                        body.push(format!("{slot}:{}", sha256_hex(&record.nbt)));
                    }
                }
                lines.push(format!("{rx},{rz}:{}", body.join(";")));
            }
        }
    }
    Ok(SaveFullRegionProjection {
        sha256: sha256_hex(lines.join("\n").as_bytes()),
        lines,
    })
}

/// `last_played_status` of the canonical protocol.
#[must_use]
pub fn last_played_status(
    value: i64,
    source: i64,
    started_ms: i64,
    finished_ms: i64,
) -> &'static str {
    if value == source {
        "unchanged"
    } else if started_ms.saturating_sub(1000) <= value && value <= finished_ms.saturating_add(1000)
    {
        "updated"
    } else {
        "violated"
    }
}

/// `size_on_disk_status` of the canonical protocol. `first_alloc_delta` is the
/// allocation delta this side accumulated during its first quit loop.
#[must_use]
pub fn size_on_disk_status(
    point: &str,
    written: i64,
    source: i64,
    first_alloc_delta: i64,
) -> &'static str {
    if point == "first" {
        if written == source {
            "first_save_unchanged"
        } else {
            "violated"
        }
    } else if written == source.saturating_add(first_alloc_delta) {
        "second_save_accumulated"
    } else {
        "violated"
    }
}

/// `level_dat_old_status` of the canonical protocol.
#[must_use]
pub fn level_dat_old_status(
    old_sha256: Option<&str>,
    point: &str,
    source_level_sha256: &str,
    first_level_sha256: &str,
) -> &'static str {
    match old_sha256 {
        None => "absent",
        Some(value) if point == "first" => {
            if value == source_level_sha256 {
                "source"
            } else {
                "violated"
            }
        }
        Some(value) => {
            if value == first_level_sha256 {
                "first-save"
            } else {
                "violated"
            }
        }
    }
}

/// `new_region_status` of the canonical protocol: `created` only when a
/// dropped region file reappeared; `absent` when the region file set is
/// unchanged.
#[must_use]
pub fn new_region_status(
    dropped: Option<(i32, i32)>,
    created: bool,
    before: &[String],
    after: &[String],
) -> &'static str {
    if dropped.is_some() {
        if created { "created" } else { "violated" }
    } else if before == after {
        "absent"
    } else {
        "violated"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_standard_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(
            sha256_hex(&vec![b'a'; 1_000_000]),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn canonical_text_matches_python_projection_shape() {
        let tag = Tag::Compound(vec![
            ("b".into(), Tag::Int(2)),
            (
                "a".into(),
                Tag::List {
                    element_type: TagType::Double,
                    values: vec![Tag::Double(f64::from_bits(0x3ff0_0000_0000_0000))],
                },
            ),
        ]);
        assert_eq!(
            tag_canon(&tag).unwrap(),
            "10{61=9:6[6:3ff0000000000000],62=3:2}"
        );
        let dup = Tag::Compound(vec![("x".into(), Tag::Byte(1)), ("x".into(), Tag::Byte(2))]);
        assert_eq!(tag_canon(&dup), Err(SaveError::DuplicateCanonicalField));
    }
}
