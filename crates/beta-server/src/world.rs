//! World sources for the Beta 1.7.3 dedicated server (NET-002-A02).
//!
//! [`SaveWorldSource`] serves chunks from a Beta save directory through
//! `beta-core`'s read-only `world`/`region` loaders. [`GeneratedWorldSource`]
//! serves deterministic Overworld terrain from `beta_core::worldgen`.
//!
//! Both sources are bounded to the configured view radius. The accepted
//! NET-002-A01 server core builds its join sequence from chunks
//! `-radius..=radius` around chunk `(0, 0)`, so "in the view radius" means
//! that square; chunks outside it are `Ok(None)`. Missing region files or
//! chunk slots are also `Ok(None)`. Provider failures are typed
//! ([`SaveWorldError`], [`GeneratedWorldError`]); the [`WorldSource`]
//! boundary converts them to `WorldSourceError::Source` because that error
//! type is fixed by `beta-protocol`.
//!
//! # Light
//!
//! Saved columns keep their original metadata, block-light and sky-light
//! nibbles. Generated columns use block light 0 and sky light [`GENERATED_SKY_LIGHT`]
//! (`0xFF`): the native client registers a fresh `uv` chunk with sky light
//! `0xFF`, and `beta-core` worldgen does not compute light. This is a
//! documented approximation, not native lighting.

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::hash::Hash;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use beta_core::nbt;
use beta_core::region::{self, RegionError, RegionFile, RegionLimits};
use beta_core::world::{self, WorldError, WorldLimits, WorldMetadata};
use beta_core::worldgen::{self, WorldGenError, WorldType};
use beta_protocol::server::{
    CHUNK_NIBBLES, ChunkColumn, MAX_VIEW_RADIUS, WorldSource, WorldSourceError,
};

/// Default number of region files kept in memory by [`SaveWorldSource`].
pub const DEFAULT_REGION_CACHE: usize = 8;

/// Default number of generated columns kept by [`GeneratedWorldSource`].
pub const DEFAULT_GENERATED_CACHE: usize = 128;

/// Sky light stored in generated columns: the native client's fresh `uv`
/// chunk default (`0xFF`, i.e. nibble 15 everywhere).
pub const GENERATED_SKY_LIGHT: u8 = 0xFF;

/// Small LRU cache with a hard element limit.
#[derive(Debug)]
struct BoundedCache<K, V> {
    capacity: usize,
    order: VecDeque<K>,
    entries: HashMap<K, V>,
}

impl<K: Eq + Hash + Clone, V: Clone> BoundedCache<K, V> {
    fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            order: VecDeque::new(),
            entries: HashMap::new(),
        }
    }

    fn len(&self) -> usize {
        self.entries.len()
    }

    fn get(&mut self, key: &K) -> Option<V> {
        let value = self.entries.get(key).cloned()?;
        self.touch(key.clone());
        Some(value)
    }

    fn touch(&mut self, key: K) {
        self.order.retain(|existing| *existing != key);
        self.order.push_back(key);
    }

    fn insert(&mut self, key: K, value: V) {
        let replaced = self.entries.insert(key.clone(), value).is_some();
        if replaced {
            self.touch(key);
        } else {
            self.order.push_back(key);
        }
        while self.order.len() > self.capacity {
            if let Some(evicted) = self.order.pop_front() {
                self.entries.remove(&evicted);
            }
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Whether `(chunk_x, chunk_z)` lies in the square view radius around
/// chunk `(0, 0)`.
fn within_view(chunk_x: i32, chunk_z: i32, view_radius: i32) -> bool {
    let radius = view_radius.max(0).unsigned_abs();
    chunk_x.unsigned_abs() <= radius && chunk_z.unsigned_abs() <= radius
}

/// Typed failures of [`SaveWorldSource`].
#[derive(Debug)]
pub enum SaveWorldError {
    /// The save file or directory could not be read.
    Io { path: PathBuf, source: io::Error },
    /// A region file failed header or record validation.
    Region(RegionError),
    /// A chunk's NBT did not match the Beta chunk schema.
    World(WorldError),
    /// The loaded arrays could not be represented as a native column.
    Column(WorldSourceError),
}

impl fmt::Display for SaveWorldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => write!(f, "cannot read {}: {source}", path.display()),
            Self::Region(error) => write!(f, "region: {error}"),
            Self::World(error) => write!(f, "world: {error}"),
            Self::Column(error) => write!(f, "column: {error}"),
        }
    }
}

impl std::error::Error for SaveWorldError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Region(error) => Some(error),
            Self::World(error) => Some(error),
            Self::Column(error) => Some(error),
        }
    }
}

impl From<RegionError> for SaveWorldError {
    fn from(error: RegionError) -> Self {
        Self::Region(error)
    }
}

impl From<WorldError> for SaveWorldError {
    fn from(error: WorldError) -> Self {
        Self::World(error)
    }
}

impl From<SaveWorldError> for WorldSourceError {
    fn from(error: SaveWorldError) -> Self {
        Self::Source(error.to_string())
    }
}

/// Region bytes cached by [`SaveWorldSource`]; `None` is an absent file.
type RegionCache = BoundedCache<(i32, i32), Option<Arc<Vec<u8>>>>;

/// Chunk provider backed by a Beta save directory (`region/r.X.Z.mcr`).
///
/// Region bytes are read once and kept in a bounded LRU cache as a read-only
/// snapshot; the server never writes to the save. `level.dat`, when present,
/// is only read by [`SaveWorldSource::level`].
pub struct SaveWorldSource {
    root: PathBuf,
    view_radius: i32,
    limits: RegionLimits,
    nbt_limits: nbt::Limits,
    world_limits: WorldLimits,
    regions: Mutex<RegionCache>,
}

impl SaveWorldSource {
    /// Creates a source rooted at a save directory, serving at most
    /// `view_radius` chunks around `(0, 0)`.
    pub fn new(root: impl Into<PathBuf>, view_radius: i32) -> Self {
        Self {
            root: root.into(),
            view_radius: view_radius.clamp(0, MAX_VIEW_RADIUS),
            limits: RegionLimits::default(),
            nbt_limits: nbt::Limits::default(),
            world_limits: WorldLimits::default(),
            regions: Mutex::new(BoundedCache::new(DEFAULT_REGION_CACHE)),
        }
    }

    /// Replaces the region cache limit (default [`DEFAULT_REGION_CACHE`]).
    #[must_use]
    pub fn with_region_cache(self, capacity: usize) -> Self {
        Self {
            regions: Mutex::new(BoundedCache::new(capacity)),
            ..self
        }
    }

    /// Configured view radius.
    #[must_use]
    pub fn view_radius(&self) -> i32 {
        self.view_radius
    }

    /// Number of region entries currently cached (bounded by the limit).
    #[must_use]
    pub fn cached_regions(&self) -> usize {
        lock(&self.regions).len()
    }

    /// Reads `level.dat` when the save has one.
    pub fn level(&self) -> Result<Option<WorldMetadata>, SaveWorldError> {
        let path = self.root.join("level.dat");
        match std::fs::read(&path) {
            Ok(bytes) => world::load_level_gzip(&bytes, self.world_limits)
                .map(Some)
                .map_err(SaveWorldError::World),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(SaveWorldError::Io {
                path,
                source: error,
            }),
        }
    }

    /// Loads one chunk column; `Ok(None)` for chunks outside the view
    /// radius, missing region files and empty region slots.
    pub fn load_chunk(
        &self,
        chunk_x: i32,
        chunk_z: i32,
    ) -> Result<Option<ChunkColumn>, SaveWorldError> {
        if !within_view(chunk_x, chunk_z, self.view_radius) {
            return Ok(None);
        }
        let Some(bytes) =
            self.region_bytes(region::region_coord(chunk_x), region::region_coord(chunk_z))?
        else {
            return Ok(None);
        };
        let region = RegionFile::open(bytes.as_slice(), self.limits)?;
        let Some(record) =
            region.read_local(region::local_coord(chunk_x), region::local_coord(chunk_z))?
        else {
            return Ok(None);
        };
        let loaded = world::load_chunk_nbt(record.nbt, (chunk_x, chunk_z), self.nbt_limits)?;
        let (blocks, data, block_light, sky_light) = loaded.data.raw_arrays();
        let column = ChunkColumn::from_native_arrays(
            blocks.to_vec(),
            data.to_vec(),
            block_light.to_vec(),
            sky_light.to_vec(),
        )
        .map_err(SaveWorldError::Column)?;
        Ok(Some(column))
    }

    /// Reads (and caches) one region file. `None` means the file is absent.
    fn region_bytes(
        &self,
        region_x: i32,
        region_z: i32,
    ) -> Result<Option<Arc<Vec<u8>>>, SaveWorldError> {
        if let Some(cached) = lock(&self.regions).get(&(region_x, region_z)) {
            return Ok(cached);
        }
        let path = self
            .root
            .join("region")
            .join(format!("r.{region_x}.{region_z}.mcr"));
        let value = match std::fs::metadata(&path) {
            Ok(metadata) => {
                if metadata.len() > self.limits.max_input_bytes as u64 {
                    return Err(SaveWorldError::Region(RegionError::LimitExceeded));
                }
                match std::fs::read(&path) {
                    Ok(bytes) => Some(Arc::new(bytes)),
                    Err(error) => {
                        return Err(SaveWorldError::Io {
                            path,
                            source: error,
                        });
                    }
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => {
                return Err(SaveWorldError::Io {
                    path,
                    source: error,
                });
            }
        };
        lock(&self.regions).insert((region_x, region_z), value.clone());
        Ok(value)
    }
}

impl WorldSource for SaveWorldSource {
    fn chunk(&self, chunk_x: i32, chunk_z: i32) -> Result<Option<ChunkColumn>, WorldSourceError> {
        self.load_chunk(chunk_x, chunk_z)
            .map_err(WorldSourceError::from)
    }
}

/// Typed failures of [`GeneratedWorldSource`].
#[derive(Debug)]
pub enum GeneratedWorldError {
    /// The deterministic generator rejected the request.
    WorldGen(WorldGenError),
    /// The generated arrays could not be represented as a native column.
    Column(WorldSourceError),
}

impl fmt::Display for GeneratedWorldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WorldGen(error) => write!(f, "worldgen: {error}"),
            Self::Column(error) => write!(f, "column: {error}"),
        }
    }
}

impl std::error::Error for GeneratedWorldError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::WorldGen(error) => Some(error),
            Self::Column(error) => Some(error),
        }
    }
}

impl From<WorldGenError> for GeneratedWorldError {
    fn from(error: WorldGenError) -> Self {
        Self::WorldGen(error)
    }
}

impl From<GeneratedWorldError> for WorldSourceError {
    fn from(error: GeneratedWorldError) -> Self {
        Self::Source(error.to_string())
    }
}

/// Deterministic Overworld provider over `beta_core::worldgen`.
///
/// Generated columns are cached in a bounded LRU cache keyed by chunk
/// coordinates. Block light is 0 and sky light is [`GENERATED_SKY_LIGHT`]
/// (documented approximation, see the module docs).
pub struct GeneratedWorldSource {
    seed: i64,
    view_radius: i32,
    cache: Mutex<BoundedCache<(i32, i32), ChunkColumn>>,
}

impl GeneratedWorldSource {
    /// Creates a generator for `seed`, serving at most `view_radius` chunks
    /// around `(0, 0)`.
    pub fn new(seed: i64, view_radius: i32) -> Self {
        Self {
            seed,
            view_radius: view_radius.clamp(0, MAX_VIEW_RADIUS),
            cache: Mutex::new(BoundedCache::new(DEFAULT_GENERATED_CACHE)),
        }
    }

    /// Replaces the column cache limit (default [`DEFAULT_GENERATED_CACHE`]).
    #[must_use]
    pub fn with_cache_capacity(self, capacity: usize) -> Self {
        Self {
            cache: Mutex::new(BoundedCache::new(capacity)),
            ..self
        }
    }

    /// World seed used by the generator.
    #[must_use]
    pub fn seed(&self) -> i64 {
        self.seed
    }

    /// Configured view radius.
    #[must_use]
    pub fn view_radius(&self) -> i32 {
        self.view_radius
    }

    /// Number of columns currently cached (bounded by the limit).
    #[must_use]
    pub fn cached_chunks(&self) -> usize {
        lock(&self.cache).len()
    }

    /// Generates (or returns a cached) column; `Ok(None)` outside the view
    /// radius.
    pub fn generate(
        &self,
        chunk_x: i32,
        chunk_z: i32,
    ) -> Result<Option<ChunkColumn>, GeneratedWorldError> {
        if !within_view(chunk_x, chunk_z, self.view_radius) {
            return Ok(None);
        }
        if let Some(column) = lock(&self.cache).get(&(chunk_x, chunk_z)) {
            return Ok(Some(column));
        }
        let generated = worldgen::generate_chunk(self.seed, chunk_x, chunk_z, WorldType::Normal)?;
        let column = ChunkColumn::from_native_arrays(
            generated.blocks.to_vec(),
            generated.metadata.to_vec(),
            vec![0; CHUNK_NIBBLES],
            vec![GENERATED_SKY_LIGHT; CHUNK_NIBBLES],
        )
        .map_err(GeneratedWorldError::Column)?;
        let mut cache = lock(&self.cache);
        // Another thread may have generated the same column meanwhile.
        if let Some(existing) = cache.get(&(chunk_x, chunk_z)) {
            return Ok(Some(existing));
        }
        cache.insert((chunk_x, chunk_z), column.clone());
        Ok(Some(column))
    }
}

impl WorldSource for GeneratedWorldSource {
    fn chunk(&self, chunk_x: i32, chunk_z: i32) -> Result<Option<ChunkColumn>, WorldSourceError> {
        self.generate(chunk_x, chunk_z)
            .map_err(WorldSourceError::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::worldgen::generate_chunk;
    use std::path::Path;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let unique = NEXT_DIR.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir().join(format!(
                "beta-server-world-{label}-{}-{unique}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("temp dir");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn generated_columns_match_worldgen_with_client_default_light() {
        let source = GeneratedWorldSource::new(42, 0);
        let column = source.chunk(0, 0).unwrap().expect("chunk in view");
        let generated = generate_chunk(42, 0, 0, WorldType::Normal).unwrap();
        let expected = ChunkColumn::from_native_arrays(
            generated.blocks.to_vec(),
            generated.metadata.to_vec(),
            vec![0; CHUNK_NIBBLES],
            vec![GENERATED_SKY_LIGHT; CHUNK_NIBBLES],
        )
        .unwrap();
        assert_eq!(column, expected);
        let (_, _, block_light, sky_light) = column.native_arrays();
        assert!(block_light.iter().all(|byte| *byte == 0));
        assert!(sky_light.iter().all(|byte| *byte == 0xFF));
    }

    #[test]
    fn generated_cache_is_bounded_and_reused() {
        let source = GeneratedWorldSource::new(0, 3).with_cache_capacity(2);
        for chunk_x in 0..4 {
            assert!(source.chunk(chunk_x, 0).unwrap().is_some());
            assert!(source.cached_chunks() <= 2);
        }
        let first = source.chunk(3, 0).unwrap();
        assert!(source.cached_chunks() <= 2);
        assert_eq!(source.chunk(3, 0).unwrap(), first);
    }

    #[test]
    fn both_sources_skip_chunks_outside_the_view_radius() {
        let missing = TempDir::new("outside").path().join("absent");
        let save = SaveWorldSource::new(&missing, 1);
        assert_eq!(save.chunk(2, 0).unwrap(), None);
        assert_eq!(save.chunk(0, -2).unwrap(), None);
        let generated = GeneratedWorldSource::new(0, 0);
        assert_eq!(generated.chunk(0, 1).unwrap(), None);
    }

    #[test]
    fn save_source_returns_none_for_missing_regions() {
        let directory = TempDir::new("missing");
        let source = SaveWorldSource::new(directory.path(), 2);
        assert_eq!(source.chunk(0, 0).unwrap(), None);
        // Missing regions are cached as absent and still reported as None.
        assert_eq!(source.chunk(0, 0).unwrap(), None);
        assert_eq!(source.cached_regions(), 1);
    }

    #[test]
    fn save_source_reports_typed_region_errors() {
        let directory = TempDir::new("corrupt");
        std::fs::create_dir_all(directory.path().join("region")).unwrap();
        // Shorter than a McRegion header: RegionFile::open rejects it.
        std::fs::write(
            directory.path().join("region").join("r.0.0.mcr"),
            vec![0xAB; 100],
        )
        .unwrap();
        let source = SaveWorldSource::new(directory.path(), 0);
        match source.chunk(0, 0) {
            Err(WorldSourceError::Source(message)) => {
                assert!(message.contains("invalid region header"), "{message}");
            }
            other => panic!("expected a typed source error, got {other:?}"),
        }
    }

    #[test]
    fn save_region_cache_is_bounded() {
        let directory = TempDir::new("bounded");
        let source = SaveWorldSource::new(directory.path(), 32).with_region_cache(1);
        assert_eq!(source.chunk(0, 0).unwrap(), None);
        assert_eq!(source.chunk(32, 0).unwrap(), None);
        assert_eq!(source.cached_regions(), 1);
    }
}
