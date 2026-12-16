//! Player-centered streaming chunk window for the viewer (WORLD-STREAMING-001-A01).
//!
//! The window is an odd N×N square (N in 1..=5, default 5), centered on the
//! player's current chunk. Crossing a chunk boundary stages the new ring,
//! unloads the far ring and rebuilds only the affected section/fluid/portal
//! meshes through the existing incremental caches.
//!
//! Chunk source policy:
//! - the chunk is read from the disposable selected-world snapshot (read-only,
//!   hash-pinned files under `save_copy_root`);
//! - when the region file is absent, or the region has no record for that
//!   chunk, the Overworld (dimension 0) falls back to the accepted
//!   `worldgen::generate_chunk` for the saved seed. Generated chunks live in
//!   memory only and are never written back to the source snapshot. Their sky
//!   light is the same bounded column pass the create-world path uses, not the
//!   native light engine;
//! - a region that exists but cannot be opened/read is an error, never a
//!   silent generation fallback. A failed load leaves the window intact;
//! - other dimensions do not generate: a missing region is an explicit error.
//!
//! Unloaded columns (edits included) go into a bounded LRU keyed by chunk
//! coordinate. When the bound is exceeded the least-recently-used column is
//! dropped with an explicit `viewer.streaming` warning. The window itself is
//! capped at 5×5 by the accepted `Scene`/`BlockScene` limits, so memory and
//! per-crossing work stay bounded.
//!
//! The window lives in a thread-local slot because `App`'s field list
//! (`main.rs`) is outside this card's ownership; the viewer event loop is
//! single-threaded. Streaming is suspended while the active dimension differs
//! from the installed source dimension (e.g. while visiting the Nether); the
//! inactive dimension slot keeps the window it last stored and is re-centered
//! on the first frame after returning. The save path still reads
//! `App::scene_chunks`, so F6 writes exactly the loaded session.

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    error::Error,
    fmt, fs,
    path::{Path, PathBuf},
    rc::Rc,
};

use beta_core::{
    block::{BlockScene, BlockSceneBounds, BlockSceneChunk},
    chunk::ChunkData,
    light::opacity_level,
    nbt::Limits,
    region::{RegionFile, RegionLimits, local_coord, region_coord},
    world::load_chunk_nbt,
    worldgen::{WorldType, generate_chunk},
};
use beta_view::{MeshLimits, Scene, SceneBounds, SceneChunk};
use sha2::{Digest, Sha256};

use crate::{
    App,
    loader::PreviewSourcePin,
    log_debug, log_warn,
    mesh_cache::{
        SectionMeshReplacements, fluid_cache_changed, join_fluid_cache_with_updates,
        section_mesh_stats, validate_section_mesh_limits,
    },
};

pub(crate) const DEFAULT_WINDOW_EDGE: u8 = 5;
pub(crate) const MAX_WINDOW_EDGE: u8 = 5;
pub(crate) const DEFAULT_EDIT_CACHE_CHUNKS: usize = 32;
pub(crate) const DEFAULT_REGION_CACHE_BYTES: usize = 16 * 1024 * 1024;

/// Errors from staging, loading or validating a streaming window update.
#[derive(Debug)]
pub(crate) enum ChunkWindowError {
    InvalidEdge(String),
    CoordinateOverflow { center: (i32, i32) },
    Source { x: i32, z: i32, message: String },
    Region { name: String, message: String },
    MissingRegion { x: i32, z: i32, dimension: i32 },
}

impl fmt::Display for ChunkWindowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidEdge(message) => write!(f, "invalid chunk window edge: {message}"),
            Self::CoordinateOverflow { center } => write!(
                f,
                "chunk window around ({}, {}) exceeds the coordinate range",
                center.0, center.1
            ),
            Self::Source { x, z, message } => {
                write!(f, "chunk ({x}, {z}) could not be loaded: {message}")
            }
            Self::Region { name, message } => {
                write!(f, "region {name} could not be read: {message}")
            }
            Self::MissingRegion { x, z, dimension } => write!(
                f,
                "chunk ({x}, {z}) is absent and dimension {dimension} has no worldgen fallback"
            ),
        }
    }
}

impl Error for ChunkWindowError {}

/// A chunk returned by a [`ChunkSource`], tagged with where it came from.
pub(crate) struct SourcedChunk {
    pub(crate) data: ChunkData,
    /// True when the chunk was synthesized by `worldgen::generate_chunk`
    /// instead of being read from the snapshot.
    pub(crate) generated: bool,
}

/// Read-only chunk provider. Implementations may keep bounded caches, but
/// must never modify the snapshot they read from.
pub(crate) trait ChunkSource {
    /// Saved dimension this source belongs to.
    fn dimension(&self) -> i32;
    /// Loads one full chunk column. Errors must not be turned into empty
    /// chunks: the caller keeps the previous window when this returns `Err`.
    fn load(&mut self, x: i32, z: i32) -> Result<SourcedChunk, ChunkWindowError>;
}

/// Source over the hash-pinned selected-world snapshot plus Overworld worldgen.
pub(crate) struct SnapshotChunkSource {
    directory: PathBuf,
    pins: BTreeMap<String, PreviewSourcePin>,
    seed: i64,
    dimension: i32,
    regions: RegionCache,
}

impl SnapshotChunkSource {
    pub(crate) fn new(
        directory: PathBuf,
        pins: Vec<PreviewSourcePin>,
        seed: i64,
        dimension: i32,
    ) -> Self {
        Self {
            directory,
            pins: pins
                .into_iter()
                .map(|pin| (pin.name.clone(), pin))
                .collect(),
            seed,
            dimension,
            regions: RegionCache::new(DEFAULT_REGION_CACHE_BYTES),
        }
    }

    /// Overworld fallback: the accepted generator for the saved seed. The
    /// generated column is kept in memory only; light is the bounded column
    /// pass, not the native light engine.
    fn generate(&self, x: i32, z: i32) -> Result<SourcedChunk, ChunkWindowError> {
        if self.dimension != 0 {
            return Err(ChunkWindowError::MissingRegion {
                x,
                z,
                dimension: self.dimension,
            });
        }
        let generated = generate_chunk(self.seed, x, z, WorldType::Normal).map_err(|error| {
            ChunkWindowError::Source {
                x,
                z,
                message: format!("worldgen: {error}"),
            }
        })?;
        let (block_light, sky_light) = bounded_lighting(&generated.blocks);
        let data = ChunkData::from_raw(
            generated.blocks.to_vec(),
            generated.metadata.to_vec(),
            block_light,
            sky_light,
        )
        .map_err(|error| ChunkWindowError::Source {
            x,
            z,
            message: format!("generated chunk: {error}"),
        })?
        .with_source_height_map(generated.height_map);
        Ok(SourcedChunk {
            data,
            generated: true,
        })
    }
}

impl ChunkSource for SnapshotChunkSource {
    fn dimension(&self) -> i32 {
        self.dimension
    }

    fn load(&mut self, x: i32, z: i32) -> Result<SourcedChunk, ChunkWindowError> {
        let (region_x, region_z) = (region_coord(x), region_coord(z));
        let name = format!("r.{region_x}.{region_z}.mcr");
        if !self.pins.contains_key(&name) {
            return self.generate(x, z);
        }
        let bytes = self.regions.get(&self.directory, &self.pins, name)?;
        let region = RegionFile::open(&bytes, RegionLimits::default()).map_err(|error| {
            ChunkWindowError::Region {
                name: format!("r.{region_x}.{region_z}.mcr"),
                message: error.to_string(),
            }
        })?;
        match region.read_local(local_coord(x), local_coord(z)) {
            Ok(Some(record)) => {
                let loaded =
                    load_chunk_nbt(record.nbt, (x, z), Limits::default()).map_err(|error| {
                        ChunkWindowError::Source {
                            x,
                            z,
                            message: error.to_string(),
                        }
                    })?;
                Ok(SourcedChunk {
                    data: loaded.data.with_source_height_map(loaded.height_map),
                    generated: false,
                })
            }
            // A region without this chunk is normal for ungenerated terrain.
            Ok(None) => self.generate(x, z),
            Err(error) => Err(ChunkWindowError::Region {
                name: format!("r.{region_x}.{region_z}.mcr"),
                message: error.to_string(),
            }),
        }
    }
}

/// Bounded LRU of raw region files. One oversized region may exceed the byte
/// bound (it is still capped by the snapshot pin), but the cache keeps at most
/// that single file in that case.
struct RegionCache {
    entries: BTreeMap<(i32, i32), Rc<Vec<u8>>>,
    order: VecDeque<(i32, i32)>,
    bytes: usize,
    max_bytes: usize,
}

impl RegionCache {
    fn new(max_bytes: usize) -> Self {
        Self {
            entries: BTreeMap::new(),
            order: VecDeque::new(),
            bytes: 0,
            max_bytes,
        }
    }

    fn get(
        &mut self,
        directory: &Path,
        pins: &BTreeMap<String, PreviewSourcePin>,
        name: String,
    ) -> Result<Rc<Vec<u8>>, ChunkWindowError> {
        let key = region_key(&name)?;
        if let Some(bytes) = self.entries.get(&key).cloned() {
            touch(&mut self.order, key);
            return Ok(bytes);
        }
        let pin = pins.get(&name).ok_or_else(|| ChunkWindowError::Region {
            name: name.clone(),
            message: "region is not part of the pinned snapshot".into(),
        })?;
        let path = directory.join(&name);
        let metadata = fs::symlink_metadata(&path).map_err(|error| ChunkWindowError::Region {
            name: name.clone(),
            message: error.to_string(),
        })?;
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(ChunkWindowError::Region {
                name,
                message: "region is not a regular non-symlink file".into(),
            });
        }
        if metadata.len() != pin.size as u64 {
            return Err(ChunkWindowError::Region {
                name,
                message: format!(
                    "size {} differs from the pinned {}",
                    metadata.len(),
                    pin.size
                ),
            });
        }
        let bytes = fs::read(&path).map_err(|error| ChunkWindowError::Region {
            name: name.clone(),
            message: error.to_string(),
        })?;
        if bytes.len() != pin.size {
            return Err(ChunkWindowError::Region {
                name,
                message: "short read".into(),
            });
        }
        let digest = format!("{:x}", Sha256::digest(&bytes));
        if digest != pin.sha256 {
            return Err(ChunkWindowError::Region {
                name,
                message: "SHA-256 differs from the pinned snapshot".into(),
            });
        }
        let bytes = Rc::new(bytes);
        self.bytes = self.bytes.saturating_add(bytes.len());
        self.entries.insert(key, bytes.clone());
        self.order.push_back(key);
        while self.bytes > self.max_bytes && self.order.len() > 1 {
            let oldest = self.order.pop_front().expect("order is non-empty");
            if let Some(removed) = self.entries.remove(&oldest) {
                self.bytes = self.bytes.saturating_sub(removed.len());
            }
        }
        Ok(bytes)
    }
}

fn region_key(name: &str) -> Result<(i32, i32), ChunkWindowError> {
    let stem = name
        .strip_suffix(".mcr")
        .ok_or_else(|| ChunkWindowError::Region {
            name: name.to_owned(),
            message: "not a region filename".into(),
        })?;
    let mut parts = stem.split('.');
    let (Some("r"), Some(x), Some(z), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(ChunkWindowError::Region {
            name: name.to_owned(),
            message: "not a region filename".into(),
        });
    };
    let parse = |value: &str| -> Result<i32, ChunkWindowError> {
        value.parse().map_err(|_| ChunkWindowError::Region {
            name: name.to_owned(),
            message: "region coordinate is not an i32".into(),
        })
    };
    Ok((parse(x)?, parse(z)?))
}

fn touch(order: &mut VecDeque<(i32, i32)>, key: (i32, i32)) {
    if let Some(index) = order.iter().position(|entry| *entry == key) {
        order.remove(index);
    }
    order.push_back(key);
}

/// Bounded LRU of unloaded chunk columns (edits included).
struct EditCache {
    entries: BTreeMap<(i32, i32), ChunkData>,
    order: VecDeque<(i32, i32)>,
    capacity: usize,
}

impl EditCache {
    fn new(capacity: usize) -> Self {
        Self {
            entries: BTreeMap::new(),
            order: VecDeque::new(),
            capacity,
        }
    }

    fn capacity(&self) -> usize {
        self.capacity
    }

    fn len(&self) -> usize {
        self.entries.len()
    }

    fn peek(&self, key: (i32, i32)) -> Option<&ChunkData> {
        self.entries.get(&key)
    }

    fn remove(&mut self, key: (i32, i32)) -> Option<ChunkData> {
        self.order.retain(|entry| *entry != key);
        self.entries.remove(&key)
    }

    /// Inserts and returns the evicted key, if any. With capacity 0 nothing is
    /// kept and the inserted key itself is reported as dropped.
    fn insert(&mut self, key: (i32, i32), data: ChunkData) -> Option<(i32, i32)> {
        if self.capacity == 0 {
            return Some(key);
        }
        if self.entries.remove(&key).is_some() {
            self.order.retain(|entry| *entry != key);
        }
        self.entries.insert(key, data);
        self.order.push_back(key);
        if self.entries.len() > self.capacity {
            let oldest = self.order.pop_front().expect("cache is non-empty");
            self.entries.remove(&oldest);
            Some(oldest)
        } else {
            None
        }
    }
}

/// One staged chunk in a [`RecenterPlan`].
struct StagedChunk {
    x: i32,
    z: i32,
    data: ChunkData,
    from_cache: bool,
    generated: bool,
}

/// Fully staged window move. Nothing observable changes until [`commit`]
/// succeeds, so a source error leaves the previous window intact.
///
/// [`commit`]: ChunkWindow::commit
pub(crate) struct RecenterPlan {
    center: (i32, i32),
    edge: u8,
    staged: Vec<StagedChunk>,
    unloaded: Vec<((i32, i32), ChunkData)>,
    chunks_changed: bool,
}

impl RecenterPlan {
    pub(crate) fn edge(&self) -> u8 {
        self.edge
    }

    /// Minimum chunk coordinate of the new square.
    pub(crate) fn min_chunk(&self) -> (i32, i32) {
        let half = i32::from(self.edge / 2);
        (self.center.0 - half, self.center.1 - half)
    }

    pub(crate) fn chunks_changed(&self) -> bool {
        self.chunks_changed
    }

    #[cfg(test)]
    pub(crate) fn loaded_keys(&self) -> Vec<(i32, i32)> {
        self.staged.iter().map(|chunk| (chunk.x, chunk.z)).collect()
    }

    #[cfg(test)]
    pub(crate) fn unloaded_keys(&self) -> Vec<(i32, i32)> {
        self.unloaded.iter().map(|(key, _)| *key).collect()
    }

    /// Candidate chunk list after the move, without touching the cache.
    pub(crate) fn preview(&self, chunks: &[SceneChunk]) -> Vec<SceneChunk> {
        let unloaded: BTreeSet<_> = self.unloaded.iter().map(|(key, _)| *key).collect();
        let mut next: Vec<_> = chunks
            .iter()
            .filter(|chunk| !unloaded.contains(&(chunk.x, chunk.z)))
            .cloned()
            .collect();
        next.extend(self.staged.iter().map(|chunk| SceneChunk {
            x: chunk.x,
            z: chunk.z,
            data: chunk.data.clone(),
        }));
        next.sort_unstable_by_key(|chunk| (chunk.z, chunk.x));
        next
    }
}

/// Counters kept for the lifetime of one window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WindowMetrics {
    pub(crate) loaded: u64,
    pub(crate) unloaded: u64,
    pub(crate) source_loads: u64,
    pub(crate) cache_hits: u64,
    pub(crate) cache_evictions: u64,
    pub(crate) generated: u64,
}

/// What one committed move did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CommitReport {
    pub(crate) loaded: usize,
    pub(crate) unloaded: usize,
    pub(crate) from_cache: usize,
    pub(crate) generated: usize,
    pub(crate) evicted: Vec<(i32, i32)>,
    pub(crate) cached_chunks: usize,
}

/// Fixed-size square window plus the bounded edit cache.
pub(crate) struct ChunkWindow {
    edge: u8,
    source: Box<dyn ChunkSource>,
    cache: EditCache,
    metrics: WindowMetrics,
    center: Option<(i32, i32)>,
    last_seen_dimension: Option<i32>,
}

impl ChunkWindow {
    pub(crate) fn new(
        edge: u8,
        source: Box<dyn ChunkSource>,
        edit_cache_chunks: usize,
    ) -> Result<Self, ChunkWindowError> {
        validate_edge(edge)?;
        Ok(Self {
            edge,
            source,
            cache: EditCache::new(edit_cache_chunks),
            metrics: WindowMetrics::default(),
            center: None,
            last_seen_dimension: None,
        })
    }

    pub(crate) fn dimension(&self) -> i32 {
        self.source.dimension()
    }

    pub(crate) fn metrics(&self) -> WindowMetrics {
        self.metrics
    }

    #[cfg(test)]
    pub(crate) fn cached_chunks(&self) -> usize {
        self.cache.len()
    }

    #[cfg(test)]
    pub(crate) fn center(&self) -> Option<(i32, i32)> {
        self.center
    }

    /// Cheap per-frame guard: true only on a boundary crossing, the first
    /// call, or the first call after a dimension switch.
    pub(crate) fn needs_recenter(&mut self, center: (i32, i32), active_dimension: i32) -> bool {
        let switched = self.last_seen_dimension != Some(active_dimension);
        self.last_seen_dimension = Some(active_dimension);
        if active_dimension != self.source.dimension() {
            return false;
        }
        switched || self.center != Some(center)
    }

    /// Stages the move to `center` around `chunks`. On error nothing in the
    /// window has changed and `chunks` is untouched.
    pub(crate) fn prepare(
        &mut self,
        center: (i32, i32),
        chunks: &[SceneChunk],
    ) -> Result<RecenterPlan, ChunkWindowError> {
        let target = square(center, self.edge)?;
        let current: BTreeSet<(i32, i32)> = chunks.iter().map(|chunk| (chunk.x, chunk.z)).collect();
        let unloaded_keys: Vec<_> = current.difference(&target).copied().collect();
        let load_keys: Vec<_> = target.difference(&current).copied().collect();
        let mut staged = Vec::with_capacity(load_keys.len());
        for (x, z) in load_keys.iter().copied() {
            if let Some(data) = self.cache.peek((x, z)) {
                staged.push(StagedChunk {
                    x,
                    z,
                    data: data.clone(),
                    from_cache: true,
                    generated: false,
                });
            } else {
                let sourced = self.source.load(x, z)?;
                staged.push(StagedChunk {
                    x,
                    z,
                    data: sourced.data,
                    from_cache: false,
                    generated: sourced.generated,
                });
            }
        }
        let mut unloaded = Vec::with_capacity(unloaded_keys.len());
        for key in unloaded_keys {
            if let Some(chunk) = chunks.iter().find(|chunk| (chunk.x, chunk.z) == key) {
                unloaded.push((key, chunk.data.clone()));
            }
        }
        Ok(RecenterPlan {
            center,
            edge: self.edge,
            chunks_changed: !staged.is_empty() || !unloaded.is_empty(),
            staged,
            unloaded,
        })
    }

    /// Publishes a prepared move: cache hits leave the LRU, unloaded columns
    /// enter it (evicting the oldest with a warning), counters advance.
    pub(crate) fn commit(&mut self, plan: RecenterPlan) -> CommitReport {
        let mut report = CommitReport {
            loaded: plan.staged.len(),
            unloaded: plan.unloaded.len(),
            ..CommitReport::default()
        };
        for chunk in &plan.staged {
            if chunk.from_cache {
                self.cache.remove((chunk.x, chunk.z));
                report.from_cache += 1;
            }
            if chunk.generated {
                report.generated += 1;
            }
        }
        for (key, data) in plan.unloaded {
            if let Some(evicted) = self.cache.insert(key, data) {
                report.evicted.push(evicted);
                log_warn!(
                    "viewer.streaming",
                    "chunk edit cache full ({} columns); dropped cached chunk ({}, {})",
                    self.cache.capacity(),
                    evicted.0,
                    evicted.1
                );
            }
        }
        self.metrics.loaded = self.metrics.loaded.saturating_add(report.loaded as u64);
        self.metrics.unloaded = self.metrics.unloaded.saturating_add(report.unloaded as u64);
        self.metrics.cache_hits = self
            .metrics
            .cache_hits
            .saturating_add(report.from_cache as u64);
        self.metrics.generated = self
            .metrics
            .generated
            .saturating_add(report.generated as u64);
        self.metrics.cache_evictions = self
            .metrics
            .cache_evictions
            .saturating_add(report.evicted.len() as u64);
        self.metrics.source_loads = self
            .metrics
            .source_loads
            .saturating_add((report.loaded - report.from_cache) as u64);
        self.center = Some(plan.center);
        report.cached_chunks = self.cache.len();
        report
    }
}

fn validate_edge(edge: u8) -> Result<(), ChunkWindowError> {
    if edge == 0 || edge > MAX_WINDOW_EDGE || edge.is_multiple_of(2) {
        return Err(ChunkWindowError::InvalidEdge(format!(
            "expected an odd edge from 1 through {MAX_WINDOW_EDGE}, got {edge}"
        )));
    }
    Ok(())
}

/// `BETA_CHUNK_WINDOW_EDGE` selects the odd window edge; default 5.
pub(crate) fn window_edge_from_env() -> Result<u8, ChunkWindowError> {
    let Some(value) = std::env::var_os("BETA_CHUNK_WINDOW_EDGE") else {
        return Ok(DEFAULT_WINDOW_EDGE);
    };
    let text = value.to_string_lossy();
    let edge: u8 = text.parse().map_err(|_| {
        ChunkWindowError::InvalidEdge(format!("BETA_CHUNK_WINDOW_EDGE={text:?} is not a number"))
    })?;
    validate_edge(edge)?;
    Ok(edge)
}

fn square(center: (i32, i32), edge: u8) -> Result<BTreeSet<(i32, i32)>, ChunkWindowError> {
    let half = i32::from(edge / 2);
    let min_x = center
        .0
        .checked_sub(half)
        .ok_or(ChunkWindowError::CoordinateOverflow { center })?;
    let max_x = center
        .0
        .checked_add(half)
        .ok_or(ChunkWindowError::CoordinateOverflow { center })?;
    let min_z = center
        .1
        .checked_sub(half)
        .ok_or(ChunkWindowError::CoordinateOverflow { center })?;
    let max_z = center
        .1
        .checked_add(half)
        .ok_or(ChunkWindowError::CoordinateOverflow { center })?;
    Ok((min_z..=max_z)
        .flat_map(|z| (min_x..=max_x).map(move |x| (x, z)))
        .collect())
}

/// Bounded column lighting for generated chunks: sky light is 15 down to the
/// first light-blocking block of a column and 0 below it; block light stays 0.
/// This mirrors the create-world path and is explicitly not native lighting.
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

thread_local! {
    static CHUNK_WINDOW: std::cell::RefCell<Option<ChunkWindow>> =
        const { std::cell::RefCell::new(None) };
}

/// Installs (or replaces) the window of the current thread.
pub(crate) fn install(window: ChunkWindow) {
    CHUNK_WINDOW.with(|slot| {
        *slot.borrow_mut() = Some(window);
    });
}

/// Runs `f` with the installed window, if any.
pub(crate) fn with_window<R>(f: impl FnOnce(&mut ChunkWindow) -> R) -> Option<R> {
    CHUNK_WINDOW.with(|slot| {
        let mut borrow = slot.borrow_mut();
        borrow.as_mut().map(f)
    })
}

impl App {
    /// Player chunk used as the window center (flight uses the camera path).
    fn streaming_center(&self) -> (i32, i32) {
        let position = if self.controller.debug_flight {
            self.controller.flight_position().map(f64::from)
        } else {
            self.controller.state.position
        };
        let x = position[0].floor() as i32;
        let z = position[2].floor() as i32;
        (
            beta_core::chunk::split_block_coord(x).0,
            beta_core::chunk::split_block_coord(z).0,
        )
    }

    /// Follows the player's chunk: stages the new ring, rebuilds only the
    /// affected meshes and publishes the window atomically.
    pub(crate) fn stream_chunk_window(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        let center = self.streaming_center();
        let active = self.dimension_runtime.active_dimension();
        let Some(needs) = with_window(|window| window.needs_recenter(center, active)) else {
            return Ok(());
        };
        if !needs {
            return Ok(());
        }
        let outcome = with_window(|window| {
            if window.dimension() != active {
                return Ok(None);
            }
            let plan = window.prepare(center, &self.scene_chunks)?;
            let chunks = plan.preview(&self.scene_chunks);
            Ok::<_, ChunkWindowError>(Some((plan, chunks)))
        });
        let Some(outcome) = outcome else {
            return Ok(());
        };
        let Some((plan, next_scene_chunks)) = outcome? else {
            return Ok(());
        };
        if !plan.chunks_changed() {
            with_window(|window| window.commit(plan));
            return Ok(());
        }
        let edge = plan.edge();
        let (min_x, min_z) = plan.min_chunk();
        let bounds = SceneBounds::new(min_x, min_z, edge, edge)?;
        let next_scene = Scene::new(bounds, next_scene_chunks.clone(), self.mappings.clone())?;
        let next_block_scene = BlockScene::new(
            BlockSceneBounds::new(min_x, min_z, edge, edge)?,
            next_scene_chunks
                .iter()
                .map(|chunk| BlockSceneChunk {
                    x: chunk.x,
                    z: chunk.z,
                    data: chunk.data.clone(),
                })
                .collect(),
        )?;

        let before: BTreeSet<(i32, i32)> = self
            .scene_chunks
            .iter()
            .map(|chunk| (chunk.x, chunk.z))
            .collect();
        let after: BTreeSet<(i32, i32)> = next_scene_chunks
            .iter()
            .map(|chunk| (chunk.x, chunk.z))
            .collect();
        // A loaded/unloaded chunk changes the border faces of its neighbours;
        // a cache reload can also carry edits into an otherwise shared chunk.
        let mut seed: BTreeSet<(i32, i32)> = before.symmetric_difference(&after).copied().collect();
        for chunk in &next_scene_chunks {
            if let Some(old) = self
                .scene_chunks
                .iter()
                .find(|old| old.x == chunk.x && old.z == chunk.z)
                && old.data != chunk.data
            {
                seed.insert((chunk.x, chunk.z));
            }
        }
        let mut dirty = seed.clone();
        for &(x, z) in &seed {
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let neighbour = (x + dx, z + dz);
                    if after.contains(&neighbour) {
                        dirty.insert(neighbour);
                    }
                }
            }
        }
        let dirty_keys: Vec<(i32, i32)> = dirty.iter().copied().collect();

        let mut section_replacements = SectionMeshReplacements::new();
        for &(x, z) in &dirty {
            if !after.contains(&(x, z)) {
                for section_y in 0..8_u8 {
                    section_replacements.insert((x, z, section_y), None);
                }
                continue;
            }
            for section_y in 0..8_u8 {
                let mesh = next_scene.mesh_section_with_tint_and_emission(
                    MeshLimits::default(),
                    (x, z),
                    section_y,
                    |id, metadata, block_x, block_z| {
                        self.climate_cache
                            .tint(&self.color_maps, id, metadata, block_x, block_z)
                    },
                    beta_core::light::emission_level,
                )?;
                let replacement =
                    (!mesh.vertices.is_empty() || mesh.unsupported_blocks != 0).then_some(mesh);
                section_replacements.insert((x, z, section_y), replacement);
            }
        }
        let new_dirty: BTreeSet<(i32, i32)> = dirty
            .iter()
            .filter(|key| after.contains(key))
            .copied()
            .collect();
        validate_section_mesh_limits(
            &self.section_meshes,
            &section_replacements,
            &new_dirty,
            MeshLimits::default(),
        )?;

        let mut fluid_replacements = Vec::with_capacity(dirty.len());
        for &(x, z) in &dirty {
            let fluid = if after.contains(&(x, z)) {
                next_scene.fluid_mesh_chunks(MeshLimits::default(), &[(x, z)])?
            } else {
                beta_view::fluid::Mesh {
                    vertices: Vec::new(),
                }
            };
            fluid_replacements.push(((x, z), (!fluid.vertices.is_empty()).then_some(fluid)));
        }
        let fluid_changed = fluid_cache_changed(&self.chunk_fluid_meshes, &fluid_replacements);
        let next_fluid_mesh = fluid_changed.then(|| {
            join_fluid_cache_with_updates(
                &self.chunk_fluid_meshes,
                &dirty_keys,
                &fluid_replacements,
            )
        });
        let prepared_portal = self.prepare_portal_meshes(&next_scene, &dirty_keys)?;

        self.upload_dirty_meshes(&section_replacements, next_fluid_mesh.as_ref())?;
        let report = with_window(|window| window.commit(plan))
            .ok_or("streaming chunk window is not installed")?;

        for (key, mesh) in fluid_replacements {
            if let Some(mesh) = mesh {
                self.chunk_fluid_meshes.insert(key, mesh);
            } else {
                self.chunk_fluid_meshes.remove(&key);
            }
        }
        for (key, mesh) in section_replacements {
            if let Some(mesh) = mesh {
                self.section_meshes.insert(key, mesh);
            } else {
                self.section_meshes.remove(&key);
            }
        }
        self.scene = next_scene;
        self.scene_chunks = next_scene_chunks;
        self.block_scene = next_block_scene;
        self.publish_portal_meshes(prepared_portal);
        if let Some(mesh) = next_fluid_mesh {
            self.fluid_mesh = mesh;
        }
        (self.visible_faces, self.unsupported_blocks) = section_mesh_stats(&self.section_meshes);
        self.loaded_chunks = self.scene.loaded_chunks();
        // A target inside a chunk that appeared/disappeared or was reloaded
        // may no longer exist: drop the hit and its partial mining progress.
        if let Some(hit) = self.aimed_hit {
            let (chunk_x, _) = beta_core::chunk::split_block_coord(hit.x);
            let (chunk_z, _) = beta_core::chunk::split_block_coord(hit.z);
            if seed.contains(&(chunk_x, chunk_z)) {
                self.aimed_hit = None;
                self.mining.reset();
                self.target_status = "no target".to_owned();
            }
        }
        let metrics = with_window(|window| window.metrics()).unwrap_or_default();
        log_debug!(
            "viewer.streaming",
            "recenter center=({}, {}) loaded={} unloaded={} from_cache={} generated={} evicted={} cached={} total_loaded={} total_unloaded={}",
            center.0,
            center.1,
            report.loaded,
            report.unloaded,
            report.from_cache,
            report.generated,
            report.evicted.len(),
            report.cached_chunks,
            metrics.loaded,
            metrics.unloaded
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::chunk::BlockData;

    struct FakeSource {
        dimension: i32,
        chunks: BTreeMap<(i32, i32), ChunkData>,
        fail: BTreeSet<(i32, i32)>,
    }

    impl FakeSource {
        fn new(dimension: i32) -> Self {
            Self {
                dimension,
                chunks: BTreeMap::new(),
                fail: BTreeSet::new(),
            }
        }
    }

    impl ChunkSource for FakeSource {
        fn dimension(&self) -> i32 {
            self.dimension
        }

        fn load(&mut self, x: i32, z: i32) -> Result<SourcedChunk, ChunkWindowError> {
            if self.fail.contains(&(x, z)) {
                return Err(ChunkWindowError::Source {
                    x,
                    z,
                    message: "synthetic region read error".into(),
                });
            }
            Ok(SourcedChunk {
                data: self
                    .chunks
                    .get(&(x, z))
                    .cloned()
                    .unwrap_or_else(|| test_chunk(1)),
                generated: false,
            })
        }
    }

    fn test_chunk(id: u8) -> ChunkData {
        let mut data = ChunkData::new();
        data.set(
            0,
            64,
            0,
            BlockData {
                id,
                metadata: 0,
                block_light: 0,
                sky_light: 15,
            },
        )
        .unwrap();
        data
    }

    fn chunks_for(center: (i32, i32), edge: u8) -> Vec<SceneChunk> {
        let mut chunks: Vec<_> = square(center, edge)
            .unwrap()
            .into_iter()
            .map(|(x, z)| SceneChunk {
                x,
                z,
                data: test_chunk(((x * 3 + z).rem_euclid(4) + 1) as u8),
            })
            .collect();
        chunks.sort_unstable_by_key(|chunk| (chunk.z, chunk.x));
        chunks
    }

    fn keys(chunks: &[SceneChunk]) -> BTreeSet<(i32, i32)> {
        chunks.iter().map(|chunk| (chunk.x, chunk.z)).collect()
    }

    fn apply(
        window: &mut ChunkWindow,
        center: (i32, i32),
        chunks: &mut Vec<SceneChunk>,
    ) -> CommitReport {
        let plan = window.prepare(center, chunks).unwrap();
        let next = plan.preview(chunks);
        assert_eq!(keys(&next), square(center, plan.edge()).unwrap());
        let report = window.commit(plan);
        *chunks = next;
        report
    }

    #[test]
    fn boundary_crossing_loads_the_new_ring_and_unloads_the_far_one() {
        let mut window = ChunkWindow::new(5, Box::new(FakeSource::new(0)), 8).unwrap();
        let mut chunks = chunks_for((0, 0), 5);
        let plan = window.prepare((1, 0), &chunks).unwrap();
        assert_eq!(
            plan.loaded_keys(),
            vec![(3, -2), (3, -1), (3, 0), (3, 1), (3, 2)]
        );
        assert_eq!(
            plan.unloaded_keys(),
            vec![(-2, -2), (-2, -1), (-2, 0), (-2, 1), (-2, 2)]
        );
        let next = plan.preview(&chunks);
        let report = window.commit(plan);
        chunks = next;
        assert_eq!(keys(&chunks), square((1, 0), 5).unwrap());
        assert_eq!((report.loaded, report.unloaded), (5, 5));
        assert_eq!(window.center(), Some((1, 0)));
        assert_eq!(window.metrics().loaded, 5);
        assert_eq!(window.metrics().unloaded, 5);
    }

    #[test]
    fn negative_coordinates_use_euclidean_chunk_math() {
        assert_eq!(region_coord(-1), -1);
        assert_eq!(local_coord(-1), 31);
        let mut window = ChunkWindow::new(5, Box::new(FakeSource::new(0)), 8).unwrap();
        let mut chunks = chunks_for((-1, -1), 5);
        let report = apply(&mut window, (-2, -1), &mut chunks);
        assert_eq!(keys(&chunks), square((-2, -1), 5).unwrap());
        assert!(keys(&chunks).contains(&(-4, -3)));
        assert_eq!((report.loaded, report.unloaded), (5, 5));
    }

    #[test]
    fn unload_then_reload_keeps_edits_from_the_bounded_cache() {
        let mut window = ChunkWindow::new(5, Box::new(FakeSource::new(0)), 8).unwrap();
        let mut chunks = chunks_for((0, 0), 5);
        chunks
            .iter_mut()
            .find(|chunk| chunk.x == -2 && chunk.z == 0)
            .unwrap()
            .data
            .set(
                1,
                70,
                1,
                BlockData {
                    id: 56,
                    metadata: 0,
                    block_light: 0,
                    sky_light: 0,
                },
            )
            .unwrap();
        apply(&mut window, (1, 0), &mut chunks);
        assert!(!keys(&chunks).contains(&(-2, 0)));
        assert_eq!(window.cached_chunks(), 5);
        let loads_before = window.metrics().source_loads;
        let plan = window.prepare((0, 0), &chunks).unwrap();
        assert!(plan.loaded_keys().contains(&(-2, 0)));
        let next = plan.preview(&chunks);
        let report = window.commit(plan);
        chunks = next;
        let reloaded = chunks
            .iter()
            .find(|chunk| chunk.x == -2 && chunk.z == 0)
            .unwrap();
        assert_eq!(reloaded.data.get(1, 70, 1).unwrap().id, 56);
        assert_eq!(report.from_cache, 5);
        assert_eq!(window.metrics().source_loads, loads_before);
        assert_eq!(window.metrics().cache_hits, 5);
    }

    #[test]
    fn edit_cache_is_bounded_and_reports_evictions() {
        let mut window = ChunkWindow::new(5, Box::new(FakeSource::new(0)), 2).unwrap();
        let mut chunks = chunks_for((0, 0), 5);
        let report = apply(&mut window, (5, 0), &mut chunks);
        assert_eq!(report.unloaded, 25);
        assert_eq!(report.evicted.len(), 23);
        assert_eq!(report.cached_chunks, 2);
        assert_eq!(window.cached_chunks(), 2);
        assert_eq!(window.metrics().cache_evictions, 23);
    }

    #[test]
    fn source_error_leaves_the_window_intact() {
        let mut source = FakeSource::new(0);
        source.fail.insert((0, 0));
        let mut window = ChunkWindow::new(5, Box::new(source), 4).unwrap();
        let mut chunks = chunks_for((0, 0), 5);
        chunks.retain(|chunk| !(chunk.x == 0 && chunk.z == 0));
        let before = chunks.clone();
        let error = match window.prepare((0, 0), &chunks) {
            Err(error) => error,
            Ok(_) => panic!("expected the staged load to fail"),
        };
        assert!(matches!(error, ChunkWindowError::Source { x: 0, z: 0, .. }));
        assert_eq!(chunks, before);
        assert_eq!(window.metrics(), WindowMetrics::default());
        assert_eq!(window.center(), None);
        assert_eq!(window.cached_chunks(), 0);
    }

    #[test]
    fn corrupt_region_is_an_atomic_error() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory =
            std::env::temp_dir().join(format!("beta-chunk-window-{}-{unique}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        // Not a multiple of 4096: RegionFile::open rejects the header.
        let bytes = vec![0_u8; 100];
        fs::write(directory.join("r.0.0.mcr"), &bytes).unwrap();
        let pin = PreviewSourcePin {
            name: "r.0.0.mcr".into(),
            size: bytes.len(),
            sha256: format!("{:x}", Sha256::digest(&bytes)),
        };
        let source = SnapshotChunkSource::new(directory.clone(), vec![pin], 42, 0);
        let mut window = ChunkWindow::new(5, Box::new(source), 4).unwrap();
        let mut chunks = chunks_for((0, 0), 5);
        chunks.retain(|chunk| !(chunk.x == 0 && chunk.z == 0));
        let before = chunks.clone();
        let error = match window.prepare((0, 0), &chunks) {
            Err(error) => error,
            Ok(_) => panic!("expected the corrupt region to fail"),
        };
        match &error {
            ChunkWindowError::Region { name, .. } => assert_eq!(name, "r.0.0.mcr"),
            other => panic!("unexpected error: {other}"),
        }
        assert_eq!(chunks, before);
        assert_eq!(window.metrics(), WindowMetrics::default());
        assert_eq!(window.cached_chunks(), 0);
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn missing_region_generates_overworld_and_refuses_other_dimensions() {
        let mut overworld = SnapshotChunkSource::new(PathBuf::from("unused"), Vec::new(), 42, 0);
        assert!(overworld.load(0, 0).unwrap().generated);
        let mut nether = SnapshotChunkSource::new(PathBuf::from("unused"), Vec::new(), 42, -1);
        match nether.load(0, 0) {
            Err(ChunkWindowError::MissingRegion { dimension: -1, .. }) => {}
            Err(other) => panic!("unexpected error: {other}"),
            Ok(_) => panic!("Nether chunks must not be generated by this fallback"),
        }
    }

    #[test]
    fn window_edge_is_odd_and_at_most_five() {
        let source = || Box::new(FakeSource::new(0)) as Box<dyn ChunkSource>;
        assert!(ChunkWindow::new(0, source(), 1).is_err());
        assert!(ChunkWindow::new(4, source(), 1).is_err());
        assert!(ChunkWindow::new(7, source(), 1).is_err());
        assert!(ChunkWindow::new(3, source(), 1).is_ok());
    }
}
