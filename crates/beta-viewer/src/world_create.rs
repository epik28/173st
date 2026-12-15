//! Disposable world creation for the Create World page (`fj`).
//!
//! The created world lives only under the viewer-owned `artifacts/` tree: one
//! level.dat written with the accepted beta-core save primitives plus a 5x5
//! spawn-centered terrain window from `worldgen::generate_chunk`. Population,
//! structures, ores, trees, entities, tile entities and player NBT are not
//! generated; the spawn is a bounded column scan, not the native spawn search,
//! and lighting is a bounded column pass, not the native light engine.
//!
//! A snapshot copies exactly the files the selected-world loader accepts
//! (`level.dat` plus region files) and writes the same markers/manifest as
//! `world_select::snapshot`, so the existing loader opens it unchanged.

use beta_core::{
    chunk::ChunkData,
    java_compat::string_hash_code,
    java_random::JavaRandom,
    light::opacity_level,
    nbt::{NamedTag, Tag},
    region::{RegionLimits, local_coord, region_coord},
    region_edit::{native_timestamp, replace_native},
    save::{
        LevelMetadataUpdate, NativeChunkState, SaveError, gzip_nbt, native_chunk_nbt,
        with_level_metadata,
    },
    worldgen::{WorldType, generate_chunk},
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    error::Error,
    fmt, fs, io,
    path::{Component, Path, PathBuf},
};

/// Native `ro` max length of the name field (UTF-16 code units).
pub const NAME_MAX_LENGTH: usize = 32;
/// Safety bound for one folder leaf; the name field is much shorter, but the
/// native collision loop can append dashes indefinitely.
pub const MAX_FOLDER_LENGTH: usize = 64;
/// The loader requires the spawn-centered 5x5 chunk window.
pub const SPAWN_CHUNK_RADIUS: i32 = 2;
/// Native level version stamped by `mx`/`ei`.
pub const WORLD_VERSION: i32 = 19132;

const SECTOR_BYTES: usize = 4096;
const MAX_LEVEL_BYTES: u64 = 16 * 1024 * 1024;
const MAX_REGION_BYTES: u64 = 64 * 1024 * 1024;

/// Marker contents written by `world_select::snapshot`; the loader compares
/// them byte for byte.
pub const WORLD_MARKER: &str = "WORLD-LOAD-001 copied inputs\n";
pub const REGION_MARKER: &str = "REGION-001 copied inputs\n";

/// The 15 characters native `fp.b` replaces with `_`, in fixture order.
pub const FOLDER_REPLACEMENTS: [char; 15] = [
    '/', '\n', '\r', '\t', '\0', '\u{000c}', '`', '?', '*', '\\', '<', '>', '|', '"', ':',
];

/// Where a viewer snapshot came from. The save action accepts only the
/// snapshot naming scheme of its own origin, so a selected Prism world can
/// never be saved from a created-world copy (or the reverse).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldOrigin {
    Selected,
    Created,
}

impl WorldOrigin {
    pub const fn snapshot_prefix(self) -> &'static str {
        match self {
            Self::Selected => "world-select-",
            Self::Created => "world-create-",
        }
    }

    pub fn accepts_snapshot(self, directory_name: &str) -> bool {
        directory_name.starts_with(self.snapshot_prefix())
    }
}

#[derive(Debug)]
pub enum CreateError {
    Io(io::Error),
    Nbt(beta_core::nbt::NbtError),
    Save(SaveError),
    Region(beta_core::region::RegionError),
    WorldGen(beta_core::worldgen::WorldGenError),
    Chunk(beta_core::chunk::ChunkError),
    UnsafeRoot,
    UnsafeFolder(String),
    FolderTooLong,
    AlreadyExists(PathBuf),
    UnsafeSnapshotEntry(String),
    SnapshotLimit(String),
    SourceChanged(String),
    InvalidLevel,
}

impl fmt::Display for CreateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "I/O: {error}"),
            Self::Nbt(error) => write!(f, "NBT: {error}"),
            Self::Save(error) => write!(f, "save primitive: {error}"),
            Self::Region(error) => write!(f, "region: {error}"),
            Self::WorldGen(error) => write!(f, "worldgen: {error}"),
            Self::Chunk(error) => write!(f, "chunk: {error}"),
            Self::UnsafeRoot => f.write_str("created-world root must be a real directory"),
            Self::UnsafeFolder(name) => write!(f, "unsafe world folder name {name:?}"),
            Self::FolderTooLong => f.write_str("world folder name is too long"),
            Self::AlreadyExists(path) => {
                write!(f, "world folder already exists: {}", path.display())
            }
            Self::UnsafeSnapshotEntry(name) => write!(f, "unsafe snapshot entry {name:?}"),
            Self::SnapshotLimit(name) => write!(f, "snapshot limit exceeded for {name:?}"),
            Self::SourceChanged(name) => write!(f, "world changed during snapshot: {name:?}"),
            Self::InvalidLevel => f.write_str("level.dat root/Data is not a compound"),
        }
    }
}

impl Error for CreateError {}

impl From<io::Error> for CreateError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<beta_core::nbt::NbtError> for CreateError {
    fn from(value: beta_core::nbt::NbtError) -> Self {
        Self::Nbt(value)
    }
}

impl From<SaveError> for CreateError {
    fn from(value: SaveError) -> Self {
        Self::Save(value)
    }
}

impl From<beta_core::region::RegionError> for CreateError {
    fn from(value: beta_core::region::RegionError) -> Self {
        Self::Region(value)
    }
}

impl From<beta_core::worldgen::WorldGenError> for CreateError {
    fn from(value: beta_core::worldgen::WorldGenError) -> Self {
        Self::WorldGen(value)
    }
}

impl From<beta_core::chunk::ChunkError> for CreateError {
    fn from(value: beta_core::chunk::ChunkError) -> Self {
        Self::Chunk(value)
    }
}

/// Java `String.trim`: removes code units `<= ' '`, not Unicode whitespace.
pub fn java_trim(value: &str) -> &str {
    value.trim_matches(|character: char| character <= '\u{20}')
}

/// Native `fp.b`: the 15 fixture characters become `_`.
pub fn sanitize_folder_char(character: char) -> char {
    if FOLDER_REPLACEMENTS.contains(&character) {
        '_'
    } else {
        character
    }
}

/// Trim then replace exactly like native `fj.k()` before the collision loop.
pub fn sanitize_folder(name: &str) -> String {
    java_trim(name).chars().map(sanitize_folder_char).collect()
}

/// Rust-side safety net around a folder leaf: native only replaces characters,
/// so `.`, `..`, an empty name or an over-long name would otherwise be a path
/// hazard. This is deliberately stricter than native, never weaker.
pub fn validate_folder(folder: &str) -> Result<(), CreateError> {
    if folder.is_empty()
        || folder == "."
        || folder == ".."
        || folder.contains(['/', '\\', '\0'])
        || !matches!(
            Path::new(folder)
                .components()
                .collect::<Vec<_>>()
                .as_slice(),
            [Component::Normal(_)]
        )
    {
        return Err(CreateError::UnsafeFolder(folder.to_owned()));
    }
    if folder.encode_utf16().count() > MAX_FOLDER_LENGTH {
        return Err(CreateError::FolderTooLong);
    }
    Ok(())
}

/// Native `fj.a(nl, String)`: sanitize, default an empty result to `World`,
/// then append `-` while the folder exists. `.`/`..` are rejected up front so
/// the collision loop can never walk the parent directory.
pub fn resolve_folder(
    name: &str,
    mut exists: impl FnMut(&str) -> bool,
) -> Result<String, CreateError> {
    let mut folder = sanitize_folder(name);
    if folder.is_empty() {
        folder.push_str("World");
    }
    validate_folder(&folder)?;
    while exists(&folder) {
        folder.push('-');
        if folder.encode_utf16().count() > MAX_FOLDER_LENGTH {
            return Err(CreateError::FolderTooLong);
        }
    }
    Ok(folder)
}

/// Native `fj.h()` seed policy: empty and `0` draw `nextLong`, a parsed number
/// is kept, anything else is `(long) String.hashCode()`. The text is not
/// trimmed first (Java `Long.parseLong` rejects surrounding spaces).
pub fn resolve_seed(text: &str, random: &mut JavaRandom) -> i64 {
    if text.is_empty() {
        return random.next_long();
    }
    match text.parse::<i64>() {
        Ok(0) => random.next_long(),
        Ok(value) => value,
        Err(_) => i64::from(string_hash_code(text)),
    }
}

/// One created world under the viewer artifacts root.
#[derive(Clone, Debug)]
pub struct CreatedWorld {
    pub directory: PathBuf,
    pub folder: String,
    pub level_name: String,
    pub seed: i64,
    pub spawn: [i32; 3],
    pub size_on_disk: i64,
    pub chunks: Vec<(i32, i32)>,
}

pub struct CreateWorldRequest<'a> {
    pub root: &'a Path,
    pub folder: &'a str,
    pub level_name: &'a str,
    pub seed: i64,
    pub now_ms: i64,
}

/// Generate a disposable world: level.dat (native Data fields, version 19132)
/// and the 5x5 spawn-centered terrain chunks around chunk (0, 0).
pub fn create_world(request: CreateWorldRequest<'_>) -> Result<CreatedWorld, CreateError> {
    validate_folder(request.folder)?;
    fs::create_dir_all(request.root)?;
    let root_meta = fs::symlink_metadata(request.root)?;
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return Err(CreateError::UnsafeRoot);
    }
    let world_dir = request.root.join(request.folder);
    if world_dir.exists() {
        return Err(CreateError::AlreadyExists(world_dir));
    }
    let result = create_world_inner(&request, &world_dir);
    if result.is_err() {
        let _ = fs::remove_dir_all(&world_dir);
    }
    result
}

fn create_world_inner(
    request: &CreateWorldRequest<'_>,
    world_dir: &Path,
) -> Result<CreatedWorld, CreateError> {
    fs::create_dir(world_dir)?;
    fs::create_dir(world_dir.join("data"))?;
    fs::write(world_dir.join("session.lock"), request.now_ms.to_be_bytes())?;

    let mut generated = BTreeMap::new();
    for chunk_z in -SPAWN_CHUNK_RADIUS..=SPAWN_CHUNK_RADIUS {
        for chunk_x in -SPAWN_CHUNK_RADIUS..=SPAWN_CHUNK_RADIUS {
            generated.insert(
                (chunk_x, chunk_z),
                generate_chunk(request.seed, chunk_x, chunk_z, WorldType::Normal)?,
            );
        }
    }

    let spawn = bounded_spawn(&generated[&(0, 0)]);

    let mut records = BTreeMap::new();
    for (&(chunk_x, chunk_z), chunk) in &generated {
        let (block_light, sky_light) = bounded_lighting(&chunk.blocks);
        let data = ChunkData::from_raw(
            chunk.blocks.to_vec(),
            chunk.metadata.to_vec(),
            block_light,
            sky_light,
        )?
        .with_source_height_map(chunk.height_map);
        let state = NativeChunkState {
            x: chunk_x,
            z: chunk_z,
            last_update: 0,
            terrain_populated: false,
            data: &data,
            height_map: &chunk.height_map,
            entities: &[],
            tile_entities: &[],
        };
        records.insert((chunk_x, chunk_z), native_chunk_nbt(&state)?);
    }

    let timestamp = native_timestamp(request.now_ms);
    let mut regions: BTreeMap<(i32, i32), Vec<u8>> = BTreeMap::new();
    for (&(chunk_x, chunk_z), nbt) in &records {
        let coords = (region_coord(chunk_x), region_coord(chunk_z));
        let region = regions
            .entry(coords)
            .or_insert_with(|| vec![0_u8; SECTOR_BYTES * 2]);
        let written = replace_native(
            region,
            local_coord(chunk_x),
            local_coord(chunk_z),
            nbt,
            timestamp,
            RegionLimits::default(),
        )?;
        *region = written.bytes;
    }
    fs::create_dir(world_dir.join("region"))?;
    let mut size_on_disk = 0_i64;
    for (&(region_x, region_z), bytes) in &regions {
        fs::write(
            world_dir
                .join("region")
                .join(format!("r.{region_x}.{region_z}.mcr")),
            bytes,
        )?;
        size_on_disk += i64::try_from(bytes.len()).map_err(|_| CreateError::FolderTooLong)?;
    }

    let root = level_root(request, spawn, size_on_disk)?;
    let level_bytes = gzip_nbt(&root)?;
    let level_new = world_dir.join("level.dat_new");
    fs::write(&level_new, &level_bytes)?;
    let level = world_dir.join("level.dat");
    if level.exists() {
        fs::rename(&level, world_dir.join("level.dat_old"))?;
    }
    fs::rename(&level_new, &level)?;

    Ok(CreatedWorld {
        directory: world_dir.to_path_buf(),
        folder: request.folder.to_owned(),
        level_name: request.level_name.to_owned(),
        seed: request.seed,
        spawn,
        size_on_disk,
        chunks: records.keys().copied().collect(),
    })
}

/// Bounded spawn choice: scan the single column (0, 0) of the generated chunk
/// from the top for the first light-blocking block and stand on it. This is
/// explicitly not the native spawn search.
fn bounded_spawn(chunk: &beta_core::worldgen::GeneratedChunk) -> [i32; 3] {
    let mut y = 0_usize;
    for scan in (0..128_usize).rev() {
        if opacity_level(chunk.blocks[scan]) > 0 {
            y = scan;
            break;
        }
    }
    [0, (y + 1).min(127) as i32, 0]
}

/// Bounded lighting pass: sky light is 15 down to the first light-blocking
/// block of each column and 0 below it; block light is left at 0. There is no
/// propagation, attenuation or source light, so this is explicitly not native
/// light-engine parity.
fn bounded_lighting(blocks: &[u8; 32_768]) -> (Vec<u8>, Vec<u8>) {
    let mut sky = vec![0_u8; 16_384];
    let block = vec![0_u8; 16_384];
    for x in 0..16_usize {
        for z in 0..16_usize {
            let mut light = 15_u8;
            for y in (0..128_usize).rev() {
                let id = blocks[(x << 11) | (z << 7) | y];
                if opacity_level(id) > 0 {
                    light = 0;
                }
                if light == 0 {
                    continue;
                }
                let index = (x << 10) | (z << 6) | (y >> 1);
                if y & 1 == 0 {
                    sky[index] |= light;
                } else {
                    sky[index] |= light << 4;
                }
            }
        }
    }
    (block, sky)
}

fn level_root(
    request: &CreateWorldRequest<'_>,
    spawn: [i32; 3],
    size_on_disk: i64,
) -> Result<NamedTag, CreateError> {
    let data = Tag::Compound(vec![
        ("RandomSeed".into(), Tag::Long(request.seed)),
        ("SpawnX".into(), Tag::Int(spawn[0])),
        ("SpawnY".into(), Tag::Int(spawn[1])),
        ("SpawnZ".into(), Tag::Int(spawn[2])),
        ("Time".into(), Tag::Long(0)),
        (
            "LevelName".into(),
            Tag::String(request.level_name.to_owned()),
        ),
        ("rainTime".into(), Tag::Int(0)),
        ("raining".into(), Tag::Byte(0)),
        ("thunderTime".into(), Tag::Int(0)),
        ("thundering".into(), Tag::Byte(0)),
    ]);
    let root = NamedTag {
        name: String::new(),
        value: Tag::Compound(vec![("Data".into(), data)]),
    };
    // `mx`/`ei` own version, LastPlayed and SizeOnDisk; build them through the
    // accepted primitive instead of duplicating the policy here.
    Ok(with_level_metadata(
        &root,
        &LevelMetadataUpdate {
            last_played: Some(request.now_ms),
            size_on_disk: Some(size_on_disk),
            version: Some(WORLD_VERSION),
        },
    )?)
}

/// Native `gs.d` always writes a Player compound, but the accepted bounded Rust
/// writer edits an existing one. A Created-origin save therefore supplies an
/// empty compound first; every field is filled by the writer itself.
pub fn ensure_player_compound(root: &NamedTag) -> Result<NamedTag, CreateError> {
    let mut updated = root.clone();
    let Tag::Compound(root_fields) = &mut updated.value else {
        return Err(CreateError::InvalidLevel);
    };
    let mut data_index = None;
    for (index, (name, _)) in root_fields.iter().enumerate() {
        if name == "Data" && data_index.replace(index).is_some() {
            return Err(CreateError::InvalidLevel);
        }
    }
    let data_index = data_index.ok_or(CreateError::InvalidLevel)?;
    let Tag::Compound(data_fields) = &mut root_fields[data_index].1 else {
        return Err(CreateError::InvalidLevel);
    };
    if data_fields.iter().any(|(name, _)| name == "Player") {
        return Ok(updated);
    }
    data_fields.push(("Player".into(), Tag::Compound(Vec::new())));
    Ok(updated)
}

/// One pinned source file of a created-world snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourcePin {
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

/// The loader-ready copy of a created world.
#[derive(Clone, Debug)]
pub struct CreatedSnapshot {
    pub directory: PathBuf,
    pub pins: Vec<SourcePin>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn valid_region_filename(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".mcr") else {
        return false;
    };
    let mut parts = stem.split('.');
    matches!(
        (parts.next(), parts.next(), parts.next(), parts.next()),
        (Some("r"), Some(x), Some(z), None)
            if x.parse::<i32>().is_ok() && z.parse::<i32>().is_ok()
    )
}

fn pin_file(path: &Path, name: &str) -> Result<SourcePin, CreateError> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(CreateError::UnsafeSnapshotEntry(name.to_owned()));
    }
    let limit = if name == "level.dat" {
        MAX_LEVEL_BYTES
    } else {
        MAX_REGION_BYTES
    };
    if meta.len() == 0 || meta.len() > limit {
        return Err(CreateError::SnapshotLimit(name.to_owned()));
    }
    let bytes = fs::read(path)?;
    let second = fs::symlink_metadata(path)?;
    if second.len() != meta.len() || second.modified().ok() != meta.modified().ok() {
        return Err(CreateError::SourceChanged(name.to_owned()));
    }
    Ok(SourcePin {
        name: name.to_owned(),
        size: bytes.len() as u64,
        sha256: sha256_hex(&bytes),
    })
}

fn snapshot_source_path(source: &Path, name: &str) -> PathBuf {
    if name == "level.dat" {
        source.join(name)
    } else {
        source.join("region").join(name)
    }
}

/// Copy a created world into a loader-ready snapshot (level.dat + region
/// files + the selected-world markers/manifest) under `destination_root`.
/// The source world is only read; every copied byte is re-hashed before and
/// after the copy.
pub fn snapshot_created_world(
    world: &CreatedWorld,
    destination_root: &Path,
    stamp: u128,
) -> Result<CreatedSnapshot, CreateError> {
    let source = fs::canonicalize(&world.directory)?;
    let source_meta = fs::symlink_metadata(&source)?;
    if source_meta.file_type().is_symlink() || !source_meta.is_dir() {
        return Err(CreateError::UnsafeRoot);
    }
    let region_dir = source.join("region");
    let region_meta = fs::symlink_metadata(&region_dir)?;
    if region_meta.file_type().is_symlink() || !region_meta.is_dir() {
        return Err(CreateError::UnsafeSnapshotEntry("region".to_owned()));
    }
    let mut names = vec!["level.dat".to_owned()];
    let mut regions = Vec::new();
    for entry in fs::read_dir(&region_dir)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| CreateError::UnsafeSnapshotEntry("<non-UTF8>".to_owned()))?;
        if !valid_region_filename(&name) {
            return Err(CreateError::UnsafeSnapshotEntry(name));
        }
        regions.push(name);
    }
    regions.sort();
    if regions.is_empty() {
        return Err(CreateError::UnsafeSnapshotEntry("region files".to_owned()));
    }
    names.extend(regions);

    let pins = names
        .iter()
        .map(|name| pin_file(&snapshot_source_path(&source, name), name))
        .collect::<Result<Vec<_>, _>>()?;

    let root_meta = fs::symlink_metadata(destination_root)?;
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return Err(CreateError::UnsafeRoot);
    }
    let destination = destination_root.join(format!("world-create-{stamp}"));
    fs::create_dir(&destination)?;
    let copy = copy_snapshot(&source, &destination, &pins);
    if let Err(error) = copy {
        let _ = fs::remove_dir_all(&destination);
        return Err(error);
    }
    Ok(CreatedSnapshot {
        directory: destination,
        pins,
    })
}

fn copy_snapshot(source: &Path, destination: &Path, pins: &[SourcePin]) -> Result<(), CreateError> {
    for pin in pins {
        let src = snapshot_source_path(source, &pin.name);
        if pin_file(&src, &pin.name)? != *pin {
            return Err(CreateError::SourceChanged(pin.name.clone()));
        }
        let bytes = fs::read(&src)?;
        let dst = destination.join(&pin.name);
        fs::write(&dst, &bytes)?;
        if pin_file(&src, &pin.name)? != *pin || pin_file(&dst, &pin.name)? != *pin {
            return Err(CreateError::SourceChanged(pin.name.clone()));
        }
    }
    fs::write(destination.join(".world-input-copy"), WORLD_MARKER)?;
    fs::write(destination.join(".region-input-copy"), REGION_MARKER)?;
    let manifest = pins
        .iter()
        .map(|pin| format!("{}\t{}\t{}\n", pin.name, pin.size, pin.sha256))
        .collect::<String>();
    fs::write(destination.join(".preview-source-hashes.tsv"), manifest)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_characters_and_trim_follow_native_fp_b() {
        for character in FOLDER_REPLACEMENTS {
            assert_eq!(sanitize_folder_char(character), '_');
        }
        assert_eq!(sanitize_folder_char('a'), 'a');
        assert_eq!(sanitize_folder("  a b  "), "a b");
        // Java trim removes only code units <= U+0020.
        assert_eq!(sanitize_folder("\u{00a0}x\u{00a0}"), "\u{00a0}x\u{00a0}");
    }

    #[test]
    fn resolve_folder_defaults_and_collides_but_rejects_paths() {
        assert_eq!(resolve_folder("   ", |_| false).unwrap(), "World");
        assert_eq!(
            resolve_folder("World", |name| name == "World").unwrap(),
            "World-"
        );
        assert_eq!(
            resolve_folder("World", |name| name == "World" || name == "World-").unwrap(),
            "World--"
        );
        assert_eq!(resolve_folder(".", |_| true).unwrap_err().to_string(), {
            "unsafe world folder name \".\""
        });
        assert!(resolve_folder("..", |_| false).is_err());
        assert!(resolve_folder("a/b", |_| false).is_ok(), "slash becomes _");
        assert!(validate_folder("").is_err());
        assert!(validate_folder(&"x".repeat(MAX_FOLDER_LENGTH + 1)).is_err());
    }

    #[test]
    fn seed_branches_match_the_native_policy() {
        let mut random = JavaRandom::new(42);
        let expected = JavaRandom::new(42).next_long();
        assert_eq!(resolve_seed("", &mut random), expected);
        let mut random = JavaRandom::new(42);
        assert_eq!(resolve_seed("0", &mut random), expected);
        assert_eq!(resolve_seed("123", &mut random), 123);
        assert_eq!(resolve_seed("-42", &mut random), -42);
        assert_eq!(resolve_seed("abc", &mut random), 96_354);
        assert_eq!(resolve_seed(" 123 ", &mut random), 31_062_094);
        assert_eq!(resolve_seed("0x10", &mut random), 1_546_855);
        assert_eq!(resolve_seed("+7", &mut random), 7);
        assert_eq!(
            resolve_seed("9223372036854775808", &mut random),
            i64::from(string_hash_code("9223372036854775808"))
        );
    }

    #[test]
    fn origin_accepts_only_its_own_snapshot_prefix() {
        assert!(WorldOrigin::Selected.accepts_snapshot("world-select-1"));
        assert!(!WorldOrigin::Selected.accepts_snapshot("world-create-1"));
        assert!(WorldOrigin::Created.accepts_snapshot("world-create-1"));
        assert!(!WorldOrigin::Created.accepts_snapshot("world-select-1"));
    }

    #[test]
    fn ensure_player_compound_is_idempotent_and_preserves_an_existing_player() {
        let root = NamedTag {
            name: String::new(),
            value: Tag::Compound(vec![(
                "Data".into(),
                Tag::Compound(vec![("Time".into(), Tag::Long(5))]),
            )]),
        };
        let with_player = ensure_player_compound(&root).unwrap();
        let Tag::Compound(fields) = &with_player.value else {
            panic!("root")
        };
        let Tag::Compound(data) = &fields[0].1 else {
            panic!("data")
        };
        assert!(
            matches!(&data[1], (name, Tag::Compound(values)) if name == "Player" && values.is_empty())
        );
        assert_eq!(ensure_player_compound(&with_player).unwrap(), with_player);
    }
}
