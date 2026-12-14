//! Bounded block targeting and creative edits over an already-loaded scene.
//!
//! This module owns no file I/O and does not persist edits. Callers provide the
//! native-confirmed set of block states that use full-cube ray geometry.

use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fmt,
};

use crate::{
    chunk::{BlockData, ChunkData, ChunkError, split_block_coord},
    geometry::{Aabb, Vec3},
    light_queue_model::{Queue, Region},
};

pub const BLOCK_REACH: f64 = 5.0;
pub const MAX_SCENE_CHUNKS: u8 = 5;
pub const MAX_RAY_STEPS: usize = 32;
/// Maximum number of cells inspected by one bounded relight operation.
pub const MAX_RELIGHT_CELLS: usize = 3 * 3 * 128 * 256;

/// Resolves states whose exact native interaction shape has been verified.
/// Returning `false` keeps a non-air state explicit as an unsupported target.
pub trait FullCubeStates {
    fn is_full_cube(&self, id: u8, metadata: u8) -> bool;
}

/// Interaction shape whose exact ray geometry has been verified against the
/// pinned native client. Unknown states must remain `Unsupported`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RayShape {
    FullCube,
    Leaves,
    LowerSlab,
    Farmland,
    Door,
    Stairs,
    Cactus,
    TallGrass,
    Sapling,
    Wheat,
    Torch,
    Liquid,
    Unsupported,
}

/// Native door selection and collision bounds for a single metadata state.
pub fn door_bounds(metadata: u8, x: i32, y: i32, z: i32) -> Aabb {
    let (x, y, z) = (f64::from(x), f64::from(y), f64::from(z));
    let mut min = [x, y, z];
    let mut max = [x + 1.0, y + 1.0, z + 1.0];
    let orientation = if metadata & 4 != 0 {
        metadata & 3
    } else {
        metadata.wrapping_sub(1) & 3
    };
    match orientation {
        0 => max[2] = z + 0.1875,
        1 => min[0] = x + 0.8125,
        2 => min[2] = z + 0.8125,
        _ => max[0] = x + 0.1875,
    }
    Aabb::new(min, max)
}

pub trait RayShapes {
    fn ray_shape(&self, id: u8, metadata: u8) -> RayShape;
}

impl<F> RayShapes for F
where
    F: Fn(u8, u8) -> RayShape,
{
    fn ray_shape(&self, id: u8, metadata: u8) -> RayShape {
        self(id, metadata)
    }
}

impl<F> FullCubeStates for F
where
    F: Fn(u8, u8) -> bool,
{
    fn is_full_cube(&self, id: u8, metadata: u8) -> bool {
        self(id, metadata)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockSceneChunk {
    pub x: i32,
    pub z: i32,
    pub data: ChunkData,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockSceneBounds {
    pub min_chunk_x: i32,
    pub min_chunk_z: i32,
    pub width: u8,
    pub depth: u8,
}

impl BlockSceneBounds {
    pub fn new(
        min_chunk_x: i32,
        min_chunk_z: i32,
        width: u8,
        depth: u8,
    ) -> Result<Self, BlockError> {
        if width == 0 || depth == 0 || width > MAX_SCENE_CHUNKS || depth > MAX_SCENE_CHUNKS {
            return Err(BlockError::InvalidBounds);
        }
        let max_chunk_x = min_chunk_x
            .checked_add(i32::from(width) - 1)
            .ok_or(BlockError::InvalidBounds)?;
        let max_chunk_z = min_chunk_z
            .checked_add(i32::from(depth) - 1)
            .ok_or(BlockError::InvalidBounds)?;
        let min_x = i64::from(min_chunk_x) * 16;
        let min_z = i64::from(min_chunk_z) * 16;
        let max_x = i64::from(max_chunk_x) * 16 + 15;
        let max_z = i64::from(max_chunk_z) * 16 + 15;
        if min_x < i64::from(i32::MIN)
            || min_z < i64::from(i32::MIN)
            || max_x > i64::from(i32::MAX)
            || max_z > i64::from(i32::MAX)
        {
            return Err(BlockError::InvalidBounds);
        }
        Ok(Self {
            min_chunk_x,
            min_chunk_z,
            width,
            depth,
        })
    }

    fn contains(self, x: i32, z: i32) -> bool {
        i64::from(x) >= i64::from(self.min_chunk_x)
            && i64::from(z) >= i64::from(self.min_chunk_z)
            && i64::from(x) < i64::from(self.min_chunk_x) + i64::from(self.width)
            && i64::from(z) < i64::from(self.min_chunk_z) + i64::from(self.depth)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockError {
    InvalidBounds,
    ChunkOutsideScene { x: i32, z: i32 },
    DuplicateChunk { x: i32, z: i32 },
    InvalidRay,
    RayStepLimit,
    InvalidMetadata(u8),
    InvalidBlockId,
    UnsupportedPlacement { id: u8, metadata: u8 },
    HitNotEditable,
    BuildHeightExceeded { y: i32 },
    StaleHit,
    TargetOccupied,
    TargetUnloaded { x: i32, y: i32, z: i32 },
    DuplicateBlockUpdate { x: i32, y: i32, z: i32 },
    RevisionExhausted,
    Chunk(ChunkError),
}

impl fmt::Display for BlockError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidBounds => write!(f, "invalid block scene bounds"),
            Self::ChunkOutsideScene { x, z } => write!(f, "chunk ({x}, {z}) is outside scene"),
            Self::DuplicateChunk { x, z } => write!(f, "duplicate chunk ({x}, {z})"),
            Self::InvalidRay => write!(
                f,
                "ray must have finite origin and nonzero finite direction"
            ),
            Self::RayStepLimit => write!(f, "ray exceeds the voxel traversal cell limit"),
            Self::InvalidMetadata(value) => {
                write!(f, "metadata {value} exceeds nibble range 0..=15")
            }
            Self::InvalidBlockId => write!(f, "air cannot be placed"),
            Self::UnsupportedPlacement { id, metadata } => {
                write!(f, "block state {id}:{metadata} is not a verified full cube")
            }
            Self::HitNotEditable => write!(f, "hit is not an editable full-cube block"),
            Self::BuildHeightExceeded { y } => {
                write!(f, "placement destination y={y} exceeds native build height")
            }
            Self::StaleHit => write!(f, "block changed since it was targeted"),
            Self::TargetOccupied => write!(f, "placement target is occupied"),
            Self::TargetUnloaded { x, y, z } => {
                write!(f, "placement target ({x}, {y}, {z}) is not loaded")
            }
            Self::DuplicateBlockUpdate { x, y, z } => {
                write!(
                    f,
                    "block-state batch contains duplicate coordinate ({x}, {y}, {z})"
                )
            }
            Self::RevisionExhausted => write!(f, "block scene revision counter is exhausted"),
            Self::Chunk(error) => write!(f, "chunk access: {error}"),
        }
    }
}

impl Error for BlockError {}

impl From<ChunkError> for BlockError {
    fn from(value: ChunkError) -> Self {
        Self::Chunk(value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockHitKind {
    FullCube,
    Leaves,
    LowerSlab,
    Farmland,
    Door,
    Stairs,
    Cactus,
    TallGrass,
    Sapling,
    Wheat,
    Torch,
    Liquid,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockHit {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    /// Beta side index: down, up, north, south, west, east = 0..5.
    pub face: u8,
    pub position: Vec3,
    pub kind: BlockHitKind,
    pub id: u8,
    pub metadata: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnsupportedBlock {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub id: u8,
    pub metadata: u8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RayResult {
    Hit(BlockHit),
    Unsupported(UnsupportedBlock),
    Unloaded { x: i32, y: i32, z: i32 },
    Miss,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockEdit {
    pub changed: (i32, i32, i32),
    /// Additional cells changed by the same atomic action.
    pub additional_changed: Vec<(i32, i32, i32)>,
    /// Chunks whose mesh may need rebuilding, in deterministic coordinate order.
    pub dirty_chunks: Vec<(i32, i32)>,
    /// Incremented only after a successful mutation.
    pub revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelightResult {
    pub changed: (i32, i32, i32),
    pub light_updates: Vec<((i32, i32, i32), u8, u8)>,
    pub dirty_chunks: Vec<(i32, i32)>,
    pub unloaded_neighbors: Vec<(i32, i32, i32)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelightError {
    InvalidQueueLimit,
    QueueLimitExceeded { limit: usize },
    InvalidCoordinate,
    InvalidMaterial,
    Scene(BlockError),
}
impl fmt::Display for RelightError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl Error for RelightError {}
impl From<BlockError> for RelightError {
    fn from(e: BlockError) -> Self {
        Self::Scene(e)
    }
}

/// Owned bounded scene, containing only chunks which have actually been loaded.
#[derive(Debug, Clone)]
pub struct BlockScene {
    bounds: BlockSceneBounds,
    chunks: BTreeMap<(i32, i32), ChunkData>,
    revision: u64,
}

impl BlockScene {
    pub fn new(bounds: BlockSceneBounds, chunks: Vec<BlockSceneChunk>) -> Result<Self, BlockError> {
        let bounds = BlockSceneBounds::new(
            bounds.min_chunk_x,
            bounds.min_chunk_z,
            bounds.width,
            bounds.depth,
        )?;
        if chunks.len() > usize::from(bounds.width) * usize::from(bounds.depth) {
            return Err(BlockError::InvalidBounds);
        }
        let mut loaded = BTreeMap::new();
        for chunk in chunks {
            if !bounds.contains(chunk.x, chunk.z) {
                return Err(BlockError::ChunkOutsideScene {
                    x: chunk.x,
                    z: chunk.z,
                });
            }
            if loaded.insert((chunk.x, chunk.z), chunk.data).is_some() {
                return Err(BlockError::DuplicateChunk {
                    x: chunk.x,
                    z: chunk.z,
                });
            }
        }
        Ok(Self {
            bounds,
            chunks: loaded,
            revision: 0,
        })
    }

    #[must_use]
    pub fn bounds(&self) -> BlockSceneBounds {
        self.bounds
    }

    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Returns the immutable NBT height snapshot for a loaded chunk, if known.
    /// This is provenance only and is not updated when the scene is edited.
    #[must_use]
    pub fn source_height_map(&self, chunk_x: i32, chunk_z: i32) -> Option<&[u8; 256]> {
        self.chunks.get(&(chunk_x, chunk_z))?.source_height_map()
    }

    /// Recomputes bounded block and sky light in the already loaded scene by
    /// replaying the native light-update queue (`fd.a`/`fd.j`/`st.a`).
    ///
    /// The operation is pure with respect to disk and reports unloaded
    /// boundary cells explicitly. `material` must return stable properties for
    /// each ID/metadata pair; its call count is unspecified.
    pub fn relight<F>(
        &mut self,
        changed: (i32, i32, i32),
        max_visited_cells: usize,
        material: F,
    ) -> Result<RelightResult, RelightError>
    where
        F: Fn(u8, u8) -> (u8, u8),
    {
        if !(1..=MAX_RELIGHT_CELLS).contains(&max_visited_cells) {
            return Err(RelightError::InvalidQueueLimit);
        }
        if !(0..128).contains(&changed.1) {
            return Err(RelightError::InvalidCoordinate);
        }
        if self
            .block(changed.0, changed.1, changed.2)
            .map_err(RelightError::from)?
            .is_none()
        {
            return Err(RelightError::InvalidCoordinate);
        }
        let original = self.clone();
        let mut next = self.clone();
        let (written, unloaded) = {
            let mut engine = RelightEngine {
                scene: &mut next,
                material: &material,
                heights: std::collections::HashMap::new(),
                queue: Queue::default(),
                written: BTreeSet::new(),
                unloaded: Vec::new(),
                changed,
                visited: 0,
                max_visited: max_visited_cells,
            };
            engine.submit_edit()?;
            engine.drain()?;
            (engine.written, engine.unloaded)
        };
        let mut updates = Vec::new();
        for &(x, y, z) in &written {
            let before = original.block(x, y, z).map_err(RelightError::from)?;
            let after = next.block(x, y, z).map_err(RelightError::from)?;
            if let (Some(before), Some(after)) = (before, after)
                && (before.block_light, before.sky_light) != (after.block_light, after.sky_light)
            {
                updates.push(((x, y, z), after.block_light, after.sky_light));
            }
        }
        let mut dirty = vec![(changed.0 >> 4, changed.2 >> 4)];
        for &((x, _, z), _, _) in &updates {
            let (cx, lx) = split_block_coord(x);
            let (cz, lz) = split_block_coord(z);
            for dx in chunk_neighbor_offsets(lx) {
                for dz in chunk_neighbor_offsets(lz) {
                    let key = (cx + dx, cz + dz);
                    if next.chunks.contains_key(&key) {
                        dirty.push(key);
                    }
                }
            }
        }
        dirty.sort_unstable();
        dirty.dedup();
        let mut unloaded = unloaded;
        unloaded.sort_unstable();
        unloaded.dedup();
        *self = next;
        Ok(RelightResult {
            changed,
            light_updates: updates,
            dirty_chunks: dirty,
            unloaded_neighbors: unloaded,
        })
    }

    pub fn block(&self, x: i32, y: i32, z: i32) -> Result<Option<BlockData>, BlockError> {
        if !(0..128).contains(&y) {
            return Ok(None);
        }
        let (cx, lx) = split_block_coord(x);
        let (cz, lz) = split_block_coord(z);
        let Some(chunk) = self.chunks.get(&(cx, cz)) else {
            return Ok(None);
        };
        Ok(Some(chunk.get(lx, y as u8, lz)?))
    }

    /// Applies a deterministic batch of already-validated runtime block states
    /// as one atomic scene revision. A failed coordinate/chunk update leaves
    /// this scene unchanged.
    pub fn apply_block_states(
        &mut self,
        updates: &[((i32, i32, i32), BlockData)],
    ) -> Result<Option<BlockEdit>, BlockError> {
        if updates.is_empty() {
            return Ok(None);
        }
        let revision = self
            .revision
            .checked_add(1)
            .ok_or(BlockError::RevisionExhausted)?;
        let mut staged = self.clone();
        let mut changed = Vec::new();
        let mut dirty_chunks = Vec::new();
        let mut seen = BTreeSet::new();
        for &((x, y, z), value) in updates {
            if !seen.insert((x, y, z)) {
                return Err(BlockError::DuplicateBlockUpdate { x, y, z });
            }
            let current = staged
                .block(x, y, z)?
                .ok_or(BlockError::TargetUnloaded { x, y, z })?;
            if current == value {
                continue;
            }
            staged.revision = self.revision;
            let edit = staged.set_block(x, y, z, value)?;
            changed.push((x, y, z));
            dirty_chunks.extend(edit.dirty_chunks);
        }
        if changed.is_empty() {
            return Ok(None);
        }
        dirty_chunks.sort_unstable();
        dirty_chunks.dedup();
        staged.revision = revision;
        *self = staged;
        Ok(Some(BlockEdit {
            changed: changed[0],
            additional_changed: changed.into_iter().skip(1).collect(),
            dirty_chunks,
            revision,
        }))
    }

    /// Find loaded torches attached to any of `changed` whose support is no
    /// longer a supported full cube. A torch or support outside this scene is
    /// left untouched because its state is unknown.
    pub fn torches_losing_support<S: FullCubeStates>(
        &self,
        before: &BlockScene,
        changed: &[(i32, i32, i32)],
        supported: &S,
    ) -> Result<Vec<(i32, i32, i32)>, BlockError> {
        let mut removed = BTreeSet::new();
        for &(x, y, z) in changed {
            let candidates = [
                (x.checked_add(1).map(|nx| (nx, y, z)), 1),
                (x.checked_sub(1).map(|nx| (nx, y, z)), 2),
                (z.checked_add(1).map(|nz| (x, y, nz)), 3),
                (z.checked_sub(1).map(|nz| (x, y, nz)), 4),
                (y.checked_add(1).map(|ny| (x, ny, z)), 5),
            ];
            for (torch_pos, metadata) in candidates {
                let Some(torch_pos) = torch_pos else { continue };
                let Some(torch) = self.block(torch_pos.0, torch_pos.1, torch_pos.2)? else {
                    continue;
                };
                if torch.id == 50 && torch.metadata == metadata {
                    let Some(old_support) = before.block(x, y, z)? else {
                        continue;
                    };
                    let Some(support) = self.block(x, y, z)? else {
                        continue;
                    };
                    // Fence top placement is explicitly confirmed by the pinned
                    // torch-placement oracle although fences are not full cubes.
                    let recognized_old_support = old_support.id == 85 && metadata == 5
                        || supported.is_full_cube(old_support.id, old_support.metadata);
                    // The reviewed native corpus establishes loss on removal
                    // (air). Unknown replacement materials are retained until
                    // their support behavior has its own native capture.
                    if recognized_old_support && support.id == 0 {
                        removed.insert(torch_pos);
                    }
                }
            }
        }
        Ok(removed.into_iter().collect())
    }

    /// Traces a normalized direction for the native controller's five-block reach.
    /// Shape support is supplied by the caller from the committed native mapping.
    pub fn raycast<S: FullCubeStates>(
        &self,
        origin: Vec3,
        direction: Vec3,
        supported: &S,
    ) -> Result<RayResult, BlockError> {
        if !finite(origin) || !finite(direction) || direction.length() == 0.0 {
            return Err(BlockError::InvalidRay);
        }
        let direction = direction.normalize();
        if !finite(direction) || direction.length() == 0.0 {
            return Err(BlockError::InvalidRay);
        }
        let end = origin.add_xyz(
            direction.x * BLOCK_REACH,
            direction.y * BLOCK_REACH,
            direction.z * BLOCK_REACH,
        );
        self.raycast_segment(origin, end, supported)
    }

    /// Traces the exact native start/end segment. A cell entered exactly at the
    /// endpoint is excluded, matching the client's open ray endpoint behavior.
    pub fn raycast_segment<S: FullCubeStates>(
        &self,
        origin: Vec3,
        end: Vec3,
        supported: &S,
    ) -> Result<RayResult, BlockError> {
        self.raycast_segment_with_shapes(origin, end, false, &|id, metadata| {
            if supported.is_full_cube(id, metadata) {
                RayShape::FullCube
            } else {
                RayShape::Unsupported
            }
        })
    }

    /// Traces a native segment with the C01-confirmed block shapes and the
    /// native stop-on-liquid option. Only those exact shapes should be supplied.
    pub fn raycast_segment_with_shapes<S: RayShapes>(
        &self,
        origin: Vec3,
        end: Vec3,
        stop_on_liquid: bool,
        shapes: &S,
    ) -> Result<RayResult, BlockError> {
        if !finite(origin) || !finite(end) {
            return Err(BlockError::InvalidRay);
        }
        let delta = origin.vector_to(end);
        if delta.x == 0.0 && delta.y == 0.0 && delta.z == 0.0 {
            return Err(BlockError::InvalidRay);
        }
        let required_cells = 1.0
            + axis_crossings(origin.x, end.x)
            + axis_crossings(origin.y, end.y)
            + axis_crossings(origin.z, end.z);
        if !required_cells.is_finite() || required_cells > MAX_RAY_STEPS as f64 {
            return Err(BlockError::RayStepLimit);
        }
        let mut cell = [
            floor_i32(origin.x)?,
            floor_i32(origin.y)?,
            floor_i32(origin.z)?,
        ];
        let step = [sign(delta.x), sign(delta.y), sign(delta.z)];
        let t_delta = [delta_t(delta.x), delta_t(delta.y), delta_t(delta.z)];
        let mut t_max = [
            first_t(origin.x, cell[0], step[0], delta.x),
            first_t(origin.y, cell[1], step[1], delta.y),
            first_t(origin.z, cell[2], step[2], delta.z),
        ];

        for _ in 0..MAX_RAY_STEPS {
            let [x, y, z] = cell;
            if (0..128).contains(&y) {
                let (cx, _) = split_block_coord(x);
                let (cz, _) = split_block_coord(z);
                if self.bounds.contains(cx, cz) {
                    let Some(block) = self.block(x, y, z)? else {
                        return Ok(RayResult::Unloaded { x, y, z });
                    };
                    if block.id != 0 {
                        let shape = shapes.ray_shape(block.id, block.metadata);
                        if shape == RayShape::Liquid && !stop_on_liquid {
                            // With stopOnLiquid=false, liquids do not participate
                            // in native block targeting.
                            let axis = min_axis(t_max);
                            if !t_max[axis].is_finite() || t_max[axis] >= 1.0 {
                                break;
                            }
                            t_max[axis] += t_delta[axis];
                            cell[axis] = cell[axis]
                                .checked_add(step[axis])
                                .ok_or(BlockError::InvalidRay)?;
                            continue;
                        }
                        let bounds = match shape {
                            RayShape::Door => door_bounds(block.metadata, x, y, z),
                            RayShape::Farmland => Aabb::new(
                                [f64::from(x), f64::from(y), f64::from(z)],
                                [
                                    f64::from(x) + 1.0,
                                    f64::from(y) + 0.9375,
                                    f64::from(z) + 1.0,
                                ],
                            ),
                            RayShape::LowerSlab => Aabb::new(
                                [f64::from(x), f64::from(y), f64::from(z)],
                                [f64::from(x) + 1.0, f64::from(y) + 0.5, f64::from(z) + 1.0],
                            ),
                            RayShape::Wheat => Aabb::new(
                                [f64::from(x), f64::from(y), f64::from(z)],
                                [f64::from(x) + 1.0, f64::from(y) + 0.25, f64::from(z) + 1.0],
                            ),
                            RayShape::TallGrass | RayShape::Sapling => {
                                let min = f64::from(0.5_f32 - 0.4_f32);
                                let max = f64::from(0.5_f32 + 0.4_f32);
                                Aabb::new(
                                    [f64::from(x) + min, f64::from(y), f64::from(z) + min],
                                    [
                                        f64::from(x) + max,
                                        f64::from(y) + f64::from(0.8_f32),
                                        f64::from(z) + max,
                                    ],
                                )
                            }
                            RayShape::Torch => crate::torch_shape::raycast_bounds(block.metadata)
                                .offset(f64::from(x), f64::from(y), f64::from(z)),
                            _ => Aabb::new(
                                [f64::from(x), f64::from(y), f64::from(z)],
                                [f64::from(x) + 1.0, f64::from(y) + 1.0, f64::from(z) + 1.0],
                            ),
                        };
                        let hit = bounds.ray_intersect(origin, end);
                        if let Some(hit) = hit {
                            if shape == RayShape::Unsupported {
                                return Ok(RayResult::Unsupported(UnsupportedBlock {
                                    x,
                                    y,
                                    z,
                                    id: block.id,
                                    metadata: block.metadata,
                                }));
                            }
                            let result = BlockHit {
                                x,
                                y,
                                z,
                                face: hit.face,
                                position: hit.position,
                                kind: match shape {
                                    RayShape::FullCube => BlockHitKind::FullCube,
                                    RayShape::Leaves => BlockHitKind::Leaves,
                                    RayShape::LowerSlab => BlockHitKind::LowerSlab,
                                    RayShape::Farmland => BlockHitKind::Farmland,
                                    RayShape::Door => BlockHitKind::Door,
                                    RayShape::Stairs => BlockHitKind::Stairs,
                                    RayShape::Cactus => BlockHitKind::Cactus,
                                    RayShape::TallGrass => BlockHitKind::TallGrass,
                                    RayShape::Sapling => BlockHitKind::Sapling,
                                    RayShape::Wheat => BlockHitKind::Wheat,
                                    RayShape::Torch => BlockHitKind::Torch,
                                    RayShape::Liquid => BlockHitKind::Liquid,
                                    RayShape::Unsupported => unreachable!("returned above"),
                                },
                                id: block.id,
                                metadata: block.metadata,
                            };
                            return Ok(RayResult::Hit(result));
                        }
                    }
                } else if cell_intersects_xz_bounds(self.bounds, x, z) {
                    return Ok(RayResult::Unloaded { x, y, z });
                }
            }

            let axis = min_axis(t_max);
            if !t_max[axis].is_finite() || t_max[axis] >= 1.0 {
                break;
            }
            t_max[axis] += t_delta[axis];
            cell[axis] = cell[axis]
                .checked_add(step[axis])
                .ok_or(BlockError::InvalidRay)?;
        }
        Ok(RayResult::Miss)
    }

    pub fn break_block<S: FullCubeStates>(
        &mut self,
        hit: BlockHit,
        supported: &S,
    ) -> Result<BlockEdit, BlockError> {
        if !matches!(
            hit.kind,
            BlockHitKind::FullCube
                | BlockHitKind::Leaves
                | BlockHitKind::Farmland
                | BlockHitKind::Stairs
                | BlockHitKind::Cactus
                | BlockHitKind::TallGrass
                | BlockHitKind::Sapling
                | BlockHitKind::Wheat
                | BlockHitKind::Torch
        ) {
            return Err(BlockError::HitNotEditable);
        }
        let current = self
            .block(hit.x, hit.y, hit.z)?
            .ok_or(BlockError::StaleHit)?;
        if current.id != hit.id || current.metadata != hit.metadata || current.id == 0 {
            return Err(BlockError::StaleHit);
        }
        if !(supported.is_full_cube(current.id, current.metadata)
            || hit.kind == BlockHitKind::Leaves && current.id == 18 && current.metadata <= 15
            || hit.kind == BlockHitKind::Farmland && current.id == 60 && current.metadata <= 15
            || hit.kind == BlockHitKind::Stairs
                && matches!(current.id, 53 | 67)
                && current.metadata < 4
            || hit.kind == BlockHitKind::Cactus && current.id == 81
            || hit.kind == BlockHitKind::TallGrass && current.id == 31 && current.metadata <= 2
            || hit.kind == BlockHitKind::Sapling && current.id == 6
            || hit.kind == BlockHitKind::Wheat && current.id == 59 && current.metadata <= 15
            || hit.kind == BlockHitKind::Torch && current.id == 50 && current.metadata <= 15)
        {
            return Err(BlockError::HitNotEditable);
        }
        let mut air = current;
        air.id = 0;
        air.metadata = 0;
        if hit.kind == BlockHitKind::Cactus {
            let mut updates = vec![((hit.x, hit.y, hit.z), air)];
            for y in hit.y + 1..128 {
                let Some(mut above) = self.block(hit.x, y, hit.z)? else {
                    break;
                };
                if above.id != 81 {
                    break;
                }
                above.id = 0;
                above.metadata = 0;
                updates.push(((hit.x, y, hit.z), above));
            }
            return self
                .apply_block_states(&updates)?
                .ok_or(BlockError::StaleHit);
        }
        self.set_block(hit.x, hit.y, hit.z, air)
    }

    pub fn place_block<S: FullCubeStates>(
        &mut self,
        hit: BlockHit,
        id: u8,
        metadata: u8,
        supported: &S,
    ) -> Result<BlockEdit, BlockError> {
        if hit.kind != BlockHitKind::FullCube {
            return Err(BlockError::HitNotEditable);
        }
        if metadata > 15 {
            return Err(BlockError::InvalidMetadata(metadata));
        }
        if id == 0 {
            return Err(BlockError::InvalidBlockId);
        }
        if !(metadata == 0 || id == 17 && metadata <= 3 || id == 35)
            || !supported.is_full_cube(id, metadata)
        {
            return Err(BlockError::UnsupportedPlacement { id, metadata });
        }
        let current = self
            .block(hit.x, hit.y, hit.z)?
            .ok_or(BlockError::StaleHit)?;
        if current.id != hit.id || current.metadata != hit.metadata || current.id == 0 {
            return Err(BlockError::StaleHit);
        }
        if !supported.is_full_cube(current.id, current.metadata) {
            return Err(BlockError::HitNotEditable);
        }
        let (dx, dy, dz) = face_offset(hit.face).ok_or(BlockError::HitNotEditable)?;
        let x = hit.x.checked_add(dx).ok_or(BlockError::HitNotEditable)?;
        let y = hit.y.checked_add(dy).ok_or(BlockError::HitNotEditable)?;
        let z = hit.z.checked_add(dz).ok_or(BlockError::HitNotEditable)?;
        if y >= 127 {
            return Err(BlockError::BuildHeightExceeded { y });
        }
        let target = self
            .block(x, y, z)?
            .ok_or(BlockError::TargetUnloaded { x, y, z })?;
        if target.id != 0 {
            return Err(BlockError::TargetOccupied);
        }
        let mut placed = target;
        placed.id = id;
        placed.metadata = metadata;
        self.set_block(x, y, z, placed)
    }

    /// Places a Beta 1.7.3 torch against the targeted normal cube.
    ///
    /// Torch metadata points away from the supporting face: 1 east, 2 west,
    /// 3 south, 4 north, and 5 floor. The native torch has no ceiling state.
    pub fn place_torch_from_hit<S: FullCubeStates>(
        &mut self,
        hit: BlockHit,
        normal_cubes: &S,
    ) -> Result<BlockEdit, BlockError> {
        if hit.kind != BlockHitKind::FullCube || !(1..=5).contains(&hit.face) {
            return Err(BlockError::HitNotEditable);
        }
        let current = self
            .block(hit.x, hit.y, hit.z)?
            .ok_or(BlockError::StaleHit)?;
        if current.id != hit.id || current.metadata != hit.metadata || current.id == 0 {
            return Err(BlockError::StaleHit);
        }
        if !normal_cubes.is_full_cube(current.id, current.metadata) {
            return Err(BlockError::HitNotEditable);
        }

        let (dx, dy, dz) = face_offset(hit.face).ok_or(BlockError::HitNotEditable)?;
        let x = hit.x.checked_add(dx).ok_or(BlockError::HitNotEditable)?;
        let y = hit.y.checked_add(dy).ok_or(BlockError::HitNotEditable)?;
        let z = hit.z.checked_add(dz).ok_or(BlockError::HitNotEditable)?;
        if y >= 127 {
            return Err(BlockError::BuildHeightExceeded { y });
        }
        let target = self
            .block(x, y, z)?
            .ok_or(BlockError::TargetUnloaded { x, y, z })?;
        if target.id != 0 {
            return Err(BlockError::TargetOccupied);
        }

        let metadata = match hit.face {
            1 => 5,
            2 => 4,
            3 => 3,
            4 => 2,
            5 => 1,
            _ => unreachable!("face validated above"),
        };
        let mut torch = target;
        torch.id = 50;
        torch.metadata = metadata;
        self.set_block(x, y, z, torch)
    }

    /// Applies the captured held-item ID 1 action against a native ID 31:0
    /// target. The side-specific result is deliberately limited to the six
    /// confirmed C01 setup faces.
    pub fn place_from_tallgrass_hit(
        &mut self,
        hit: BlockHit,
        held_id: u8,
        held_metadata: u8,
    ) -> Result<BlockEdit, BlockError> {
        if hit.kind != BlockHitKind::TallGrass
            || hit.id != 31
            || hit.metadata != 0
            || held_id != 1
            || held_metadata != 0
            || hit.face > 5
        {
            return Err(BlockError::UnsupportedPlacement {
                id: held_id,
                metadata: held_metadata,
            });
        }
        let current = self
            .block(hit.x, hit.y, hit.z)?
            .ok_or(BlockError::StaleHit)?;
        if current.id != hit.id || current.metadata != hit.metadata {
            return Err(BlockError::StaleHit);
        }
        let (dx, dy, dz) = face_offset(hit.face).ok_or(BlockError::HitNotEditable)?;
        let x = hit.x.checked_add(dx).ok_or(BlockError::HitNotEditable)?;
        let y = hit.y.checked_add(dy).ok_or(BlockError::HitNotEditable)?;
        let z = hit.z.checked_add(dz).ok_or(BlockError::HitNotEditable)?;
        if y >= 127 {
            return Err(BlockError::BuildHeightExceeded { y });
        }
        let target = self
            .block(x, y, z)?
            .ok_or(BlockError::TargetUnloaded { x, y, z })?;
        if target.id != 0 {
            return Err(BlockError::TargetOccupied);
        }
        let mut placed = target;
        placed.id = if matches!(hit.face, 2 | 4) { 13 } else { 1 };
        placed.metadata = 0;
        let revision = self
            .revision
            .checked_add(1)
            .ok_or(BlockError::RevisionExhausted)?;
        let mut staged = self.clone();
        let mut cleared = current;
        cleared.id = 0;
        cleared.metadata = 0;
        let removed = staged.set_block(hit.x, hit.y, hit.z, cleared)?;
        // Both writes form one user action and therefore share one revision.
        staged.revision = self.revision;
        let mut edit = staged.set_block(x, y, z, placed)?;
        staged.revision = revision;
        edit.revision = revision;
        edit.additional_changed.push((hit.x, hit.y, hit.z));
        edit.dirty_chunks.extend(removed.dirty_chunks);
        edit.dirty_chunks.sort_unstable();
        edit.dirty_chunks.dedup();
        *self = staged;
        Ok(edit)
    }

    fn set_block(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        value: BlockData,
    ) -> Result<BlockEdit, BlockError> {
        let (cx, lx) = split_block_coord(x);
        let (cz, lz) = split_block_coord(z);
        let next_revision = self
            .revision
            .checked_add(1)
            .ok_or(BlockError::RevisionExhausted)?;
        let chunk = self
            .chunks
            .get_mut(&(cx, cz))
            .ok_or(BlockError::TargetUnloaded { x, y, z })?;
        chunk.set(
            lx,
            u8::try_from(y).map_err(|_| BlockError::HitNotEditable)?,
            lz,
            value,
        )?;
        self.revision = next_revision;
        let mut dirty = vec![(cx, cz)];
        // Fluid corner heights sample diagonal chunks too. Rebuild all chunks
        // touching the edited chunk corner, not only cardinal edge neighbors.
        for dx in chunk_neighbor_offsets(lx) {
            for dz in chunk_neighbor_offsets(lz) {
                if dx == 0 && dz == 0 {
                    continue;
                }
                let key = (cx + dx, cz + dz);
                if self.chunks.contains_key(&key) && !dirty.contains(&key) {
                    dirty.push(key);
                }
            }
        }
        dirty.sort_unstable();
        Ok(BlockEdit {
            changed: (x, y, z),
            additional_changed: Vec::new(),
            dirty_chunks: dirty,
            revision: self.revision,
        })
    }
}

/// Native `fd.C`/`fd.j` queue limit: the original clears the list above one
/// million pending regions. The bounded port reports it as an error instead of
/// silently continuing with incomplete light.
const NATIVE_QUEUE_LIMIT: usize = 1_000_000;
/// `fd.j` processes at most 499 regions per call and is called until empty.
const NATIVE_REGIONS_PER_CALL: usize = 499;
/// `st.a` silently skips regions above this volume.
const NATIVE_MAX_REGION_VOLUME: i32 = 32768;
/// Neighbor order of `st.a`: -X, +X, -Z, +Y, +Z, -Y.
const NEIGHBORS: [(i32, i32, i32); 6] = [
    (-1, 0, 0),
    (1, 0, 0),
    (0, 0, -1),
    (0, 1, 0),
    (0, 0, 1),
    (0, -1, 0),
];

/// Mutable view of one scene while the native light queue drains.
struct RelightEngine<'a, F> {
    scene: &'a mut BlockScene,
    material: &'a F,
    /// Maintained height map equivalent (`lm.h`): top opaque cell + 1, or 0.
    heights: std::collections::HashMap<(i32, i32), i32>,
    queue: Queue,
    /// Cells whose nibble was written; the final diff filters no-ops.
    written: BTreeSet<(i32, i32, i32)>,
    unloaded: Vec<(i32, i32, i32)>,
    changed: (i32, i32, i32),
    visited: usize,
    max_visited: usize,
}

impl<F> RelightEngine<'_, F>
where
    F: Fn(u8, u8) -> (u8, u8),
{
    fn chunk_loaded(&self, chunk_x: i32, chunk_z: i32) -> bool {
        self.scene.chunks.contains_key(&(chunk_x, chunk_z))
    }

    /// `fd.b(x, 0, z, 1)`: every chunk intersecting x-1..x+1 and z-1..z+1.
    fn column_available(&self, x: i32, z: i32) -> bool {
        let min_x = x.wrapping_sub(1) >> 4;
        let max_x = x.wrapping_add(1) >> 4;
        let min_z = z.wrapping_sub(1) >> 4;
        let max_z = z.wrapping_add(1) >> 4;
        (min_x..=max_x)
            .all(|chunk_x| (min_z..=max_z).all(|chunk_z| self.chunk_loaded(chunk_x, chunk_z)))
    }

    fn height(&mut self, x: i32, z: i32) -> i32 {
        if let Some(&height) = self.heights.get(&(x, z)) {
            return height;
        }
        let height = self.scan_height(x, z, None);
        self.heights.insert((x, z), height);
        height
    }

    fn scan_height(&self, x: i32, z: i32, skip: Option<i32>) -> i32 {
        for y in (0..128).rev() {
            if skip == Some(y) {
                continue;
            }
            let Ok(Some(block)) = self.scene.block(x, y, z) else {
                continue;
            };
            if (self.material)(block.id, block.metadata).0 != 0 {
                return y + 1;
            }
        }
        0
    }

    /// `fd.a(eb, x, y, z)`: saved light with native y clamping; unloaded
    /// chunks read as zero.
    fn light(&self, sky: bool, x: i32, y: i32, z: i32) -> u8 {
        let y = y.clamp(0, 127) as u8;
        let (chunk_x, local_x) = split_block_coord(x);
        let (chunk_z, local_z) = split_block_coord(z);
        let Some(chunk) = self.scene.chunks.get(&(chunk_x, chunk_z)) else {
            return 0;
        };
        let Ok(block) = chunk.get(local_x, y, local_z) else {
            return 0;
        };
        if sky {
            block.sky_light
        } else {
            block.block_light
        }
    }

    /// `fd.b(eb, x, y, z, value)`: writes one light nibble and records it.
    fn write_light(
        &mut self,
        sky: bool,
        x: i32,
        y: i32,
        z: i32,
        value: u8,
    ) -> Result<(), RelightError> {
        if !(0..128).contains(&y) {
            return Ok(());
        }
        let (chunk_x, local_x) = split_block_coord(x);
        let (chunk_z, local_z) = split_block_coord(z);
        let Some(chunk) = self.scene.chunks.get_mut(&(chunk_x, chunk_z)) else {
            return Ok(());
        };
        let mut block = chunk
            .get(local_x, y as u8, local_z)
            .map_err(|error| RelightError::Scene(error.into()))?;
        let current = if sky {
            &mut block.sky_light
        } else {
            &mut block.block_light
        };
        if *current == value {
            return Ok(());
        }
        *current = value;
        chunk
            .set(local_x, y as u8, local_z, block)
            .map_err(|error| RelightError::Scene(error.into()))?;
        self.written.insert((x, y, z));
        Ok(())
    }

    /// `fd.o(x, y, z)`: above the height map is direct sky; outside the
    /// world above is open, below is covered, unloaded chunks are covered.
    fn can_see_sky(&mut self, x: i32, y: i32, z: i32) -> bool {
        if y < 0 {
            return false;
        }
        if y >= 128 {
            return true;
        }
        let (chunk_x, _) = split_block_coord(x);
        let (chunk_z, _) = split_block_coord(z);
        if !self.chunk_loaded(chunk_x, chunk_z) {
            return false;
        }
        y >= self.height(x, z)
    }

    /// `fd.a(eb, bounds, merge)`: offers a region to the native queue.
    fn enqueue(
        &mut self,
        sky: bool,
        min: [i32; 3],
        max: [i32; 3],
        merge: bool,
    ) -> Result<(), RelightError> {
        let middle_x = min[0].wrapping_add(max[0]) / 2;
        let middle_z = min[2].wrapping_add(max[2]) / 2;
        if !self.chunk_loaded(middle_x >> 4, middle_z >> 4) {
            return Ok(());
        }
        self.queue.enqueue(Region::new(sky, min, max), merge);
        if self.queue.len() > NATIVE_QUEUE_LIMIT {
            return Err(RelightError::QueueLimitExceeded {
                limit: NATIVE_QUEUE_LIMIT,
            });
        }
        Ok(())
    }

    /// `fd.a(eb, x, y, z, level)`: queues a point only when the value the
    /// propagation expects differs from the saved one.
    fn enqueue_point(
        &mut self,
        sky: bool,
        x: i32,
        y: i32,
        z: i32,
        mut level: u8,
    ) -> Result<(), RelightError> {
        if !(0..128).contains(&y) {
            return Ok(());
        }
        let (chunk_x, _) = split_block_coord(x);
        let (chunk_z, _) = split_block_coord(z);
        if !self.chunk_loaded(chunk_x, chunk_z) {
            return Ok(());
        }
        if sky {
            if self.can_see_sky(x, y, z) {
                level = 15;
            }
        } else if let Some(block) = self.scene.block(x, y, z).map_err(RelightError::from)? {
            let emission = (self.material)(block.id, block.metadata).1;
            if emission > level {
                level = emission;
            }
        }
        if self.light(sky, x, y, z) != level {
            self.enqueue(sky, [x, y, z], [x, y, z], true)?;
        }
        Ok(())
    }

    /// The enqueue/st.a side of one native block change, reconstructed from
    /// the edited scene: `lm.a` height-map update, point regions, `lm.c`
    /// neighbour height refresh and the capture driver's 3x3x3 settle region.
    fn submit_edit(&mut self) -> Result<(), RelightError> {
        let (x, y, z) = self.changed;
        // The probes submit a wide 3x3 column region for the no-edit sparse
        // case; keep that region as the base of every native edit as well.
        self.enqueue(
            true,
            [x.wrapping_sub(1), 0, z.wrapping_sub(1)],
            [x.wrapping_add(1), 127, z.wrapping_add(1)],
            true,
        )?;
        let block = self
            .scene
            .block(x, y, z)
            .map_err(RelightError::from)?
            .ok_or(RelightError::InvalidCoordinate)?;
        let opacity = (self.material)(block.id, block.metadata).0;
        let height_without_cell = self.scan_height(x, z, Some(y));
        if opacity != 0 && y >= height_without_cell {
            // lm.a: an opaque block above the old height column.
            self.run_height_update(x, y + 1, z, height_without_cell)?;
        } else if opacity == 0 {
            let height = self.scan_height(x, z, None);
            if height <= y {
                // lm.a: the removed block was the top of its column.
                self.run_height_update(x, y, z, y + 1)?;
            }
        }
        // lm.a queues both light types for the changed cell.
        self.enqueue(true, [x, y, z], [x, y, z], true)?;
        self.enqueue(false, [x, y, z], [x, y, z], true)?;
        // lm.c refreshes the four neighbouring columns against the new height.
        let height = self.height(x, z);
        for (neighbor_x, neighbor_z) in [
            (x.wrapping_sub(1), z),
            (x.wrapping_add(1), z),
            (x, z.wrapping_sub(1)),
            (x, z.wrapping_add(1)),
        ] {
            let neighbor_height = self.neighbor_height(neighbor_x, neighbor_z);
            if neighbor_height > height {
                self.enqueue(
                    true,
                    [neighbor_x, height, neighbor_z],
                    [neighbor_x, neighbor_height, neighbor_z],
                    true,
                )?;
            } else if neighbor_height < height {
                self.enqueue(
                    true,
                    [neighbor_x, neighbor_height, neighbor_z],
                    [neighbor_x, height, neighbor_z],
                    true,
                )?;
            }
        }
        // The native capture driver settles the 3x3x3 neighbourhood of an edit.
        self.enqueue(
            true,
            [x.wrapping_sub(1), y.wrapping_sub(1), z.wrapping_sub(1)],
            [x.wrapping_add(1), y.wrapping_add(1), z.wrapping_add(1)],
            true,
        )?;
        Ok(())
    }

    fn neighbor_height(&mut self, x: i32, z: i32) -> i32 {
        let (chunk_x, _) = split_block_coord(x);
        let (chunk_z, _) = split_block_coord(z);
        if !self.chunk_loaded(chunk_x, chunk_z) {
            return 0;
        }
        self.height(x, z)
    }

    /// `lm.g(x, height, z)`: maintain the height map and rewrite the affected
    /// sky column directly, then queue the follow-up regions.
    fn run_height_update(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        old_height: i32,
    ) -> Result<(), RelightError> {
        let mut new_height = y.max(old_height);
        while new_height > 0 {
            let Some(block) = self
                .scene
                .block(x, new_height - 1, z)
                .map_err(RelightError::from)?
            else {
                break;
            };
            if (self.material)(block.id, block.metadata).0 != 0 {
                break;
            }
            new_height -= 1;
        }
        if new_height == old_height {
            return Ok(());
        }
        self.heights.insert((x, z), new_height);
        if new_height < old_height {
            for sky_y in new_height..old_height {
                self.write_light(true, x, sky_y, z, 15)?;
            }
        } else {
            self.enqueue(true, [x, old_height, z], [x, new_height, z], true)?;
            for sky_y in old_height..new_height {
                self.write_light(true, x, sky_y, z, 0)?;
            }
        }
        let mut level: i32 = 15;
        let mut sky_y = new_height;
        while sky_y > 0 && level > 0 {
            sky_y -= 1;
            let Some(block) = self.scene.block(x, sky_y, z).map_err(RelightError::from)? else {
                break;
            };
            let mut opacity = i32::from((self.material)(block.id, block.metadata).0);
            if opacity == 0 {
                opacity = 1;
            }
            level -= opacity;
            if level < 0 {
                level = 0;
            }
            self.write_light(true, x, sky_y, z, level as u8)?;
        }
        while sky_y > 0 {
            let Some(block) = self
                .scene
                .block(x, sky_y - 1, z)
                .map_err(RelightError::from)?
            else {
                break;
            };
            if (self.material)(block.id, block.metadata).0 != 0 {
                break;
            }
            sky_y -= 1;
        }
        if sky_y != new_height {
            self.enqueue(
                true,
                [x.wrapping_sub(1), sky_y, z.wrapping_sub(1)],
                [x.wrapping_add(1), new_height, z.wrapping_add(1)],
                true,
            )?;
        }
        Ok(())
    }

    /// Drains the queue in native `fd.j` batches of 499 regions.
    fn drain(&mut self) -> Result<(), RelightError> {
        while !self.queue.is_empty() {
            for _ in 0..NATIVE_REGIONS_PER_CALL {
                let Some(region) = self.queue.pop() else {
                    break;
                };
                self.process(region)?;
            }
        }
        Ok(())
    }

    /// `st.a(fd)`: walks one region and propagates the selected light type.
    fn process(&mut self, region: Region) -> Result<(), RelightError> {
        let dx = region.max[0].wrapping_sub(region.min[0]).wrapping_add(1);
        let dy = region.max[1].wrapping_sub(region.min[1]).wrapping_add(1);
        let dz = region.max[2].wrapping_sub(region.min[2]).wrapping_add(1);
        if dx.wrapping_mul(dy).wrapping_mul(dz) > NATIVE_MAX_REGION_VOLUME {
            return Ok(());
        }
        if region.min[0] > region.max[0] || region.min[2] > region.max[2] {
            return Ok(());
        }
        let min_y = region.min[1].max(0);
        let max_y = region.max[1].min(127);
        let mut x = region.min[0];
        loop {
            let mut z = region.min[2];
            loop {
                if self.column_available(x, z) {
                    for y in min_y..=max_y {
                        self.process_cell(region.sky, x, y, z, region, max_y)?;
                    }
                } else {
                    for y in min_y..=max_y {
                        if self
                            .scene
                            .block(x, y, z)
                            .map_err(RelightError::from)?
                            .is_none()
                            && self.is_changed_side_neighbor(x, y, z)
                        {
                            self.unloaded.push((x, y, z));
                        }
                    }
                }
                if z == region.max[2] {
                    break;
                }
                z = z.wrapping_add(1);
            }
            if x == region.max[0] {
                break;
            }
            x = x.wrapping_add(1);
        }
        Ok(())
    }

    fn is_changed_side_neighbor(&self, x: i32, y: i32, z: i32) -> bool {
        let dx = i64::from(x) - i64::from(self.changed.0);
        let dy = i64::from(y) - i64::from(self.changed.1);
        let dz = i64::from(z) - i64::from(self.changed.2);
        dx.abs() + dz.abs() == 1 && dy.abs() <= 1
    }

    fn process_cell(
        &mut self,
        sky: bool,
        x: i32,
        y: i32,
        z: i32,
        region: Region,
        max_y: i32,
    ) -> Result<(), RelightError> {
        self.visited += 1;
        if self.visited > self.max_visited {
            return Err(RelightError::QueueLimitExceeded {
                limit: self.max_visited,
            });
        }
        let old = self.light(sky, x, y, z);
        let block = self
            .scene
            .block(x, y, z)
            .map_err(RelightError::from)?
            .ok_or(RelightError::InvalidCoordinate)?;
        let (opacity, emission_level) = (self.material)(block.id, block.metadata);
        if emission_level > 15 {
            return Err(RelightError::InvalidMaterial);
        }
        let attenuation = opacity.max(1);
        let mut emission = 0;
        if sky {
            if self.can_see_sky(x, y, z) {
                emission = 15;
            }
        } else if emission_level > emission {
            emission = emission_level;
        }
        let mut expected = 0;
        if attenuation < 15 || emission != 0 {
            let mut max_neighbor = 0;
            for (dx, dy, dz) in NEIGHBORS {
                max_neighbor = max_neighbor.max(self.light(
                    sky,
                    x.wrapping_add(dx),
                    y + dy,
                    z.wrapping_add(dz),
                ));
            }
            expected = max_neighbor.saturating_sub(attenuation);
            if emission > expected {
                expected = emission;
            }
        }
        if old == expected {
            return Ok(());
        }
        self.write_light(sky, x, y, z, expected)?;
        let next_level = expected.saturating_sub(1);
        self.enqueue_point(sky, x.wrapping_sub(1), y, z, next_level)?;
        self.enqueue_point(sky, x, y.wrapping_sub(1), z, next_level)?;
        self.enqueue_point(sky, x, y, z.wrapping_sub(1), next_level)?;
        if x.wrapping_add(1) >= region.max[0] {
            self.enqueue_point(sky, x.wrapping_add(1), y, z, next_level)?;
        }
        if y + 1 >= max_y {
            self.enqueue_point(sky, x, y + 1, z, next_level)?;
        }
        if z.wrapping_add(1) >= region.max[2] {
            self.enqueue_point(sky, x, y, z.wrapping_add(1), next_level)?;
        }
        Ok(())
    }
}

fn finite(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn floor_i32(value: f64) -> Result<i32, BlockError> {
    let value = value.floor();
    if value < f64::from(i32::MIN) || value > f64::from(i32::MAX) {
        Err(BlockError::InvalidRay)
    } else {
        Ok(value as i32)
    }
}

fn sign(value: f64) -> i32 {
    if value > 0.0 {
        1
    } else if value < 0.0 {
        -1
    } else {
        0
    }
}

fn delta_t(direction: f64) -> f64 {
    if direction == 0.0 {
        f64::INFINITY
    } else {
        direction.abs().recip()
    }
}

/// Number of voxel-boundary crossings before the open segment endpoint.
fn axis_crossings(start: f64, end: f64) -> f64 {
    if end > start {
        let crossings = end.floor() - start.floor();
        if end.fract() == 0.0 {
            (crossings - 1.0).max(0.0)
        } else {
            crossings
        }
    } else if end < start {
        start.floor() - end.floor()
    } else {
        0.0
    }
}

fn first_t(origin: f64, cell: i32, step: i32, direction: f64) -> f64 {
    if step == 0 {
        f64::INFINITY
    } else {
        let plane = if step > 0 {
            f64::from(cell) + 1.0
        } else {
            f64::from(cell)
        };
        (plane - origin) / direction
    }
}

fn min_axis(values: [f64; 3]) -> usize {
    if values[0] <= values[1] && values[0] <= values[2] {
        0
    } else if values[1] <= values[2] {
        1
    } else {
        2
    }
}

fn face_offset(face: u8) -> Option<(i32, i32, i32)> {
    match face {
        0 => Some((0, -1, 0)),
        1 => Some((0, 1, 0)),
        2 => Some((0, 0, -1)),
        3 => Some((0, 0, 1)),
        4 => Some((-1, 0, 0)),
        5 => Some((1, 0, 0)),
        _ => None,
    }
}

fn chunk_neighbor_offsets(local: u8) -> impl Iterator<Item = i32> {
    let at_low_edge = local == 0;
    let at_high_edge = local == 15;
    [-1, 0, 1].into_iter().filter(move |offset| match offset {
        -1 => at_low_edge,
        1 => at_high_edge,
        _ => true,
    })
}

fn cell_intersects_xz_bounds(bounds: BlockSceneBounds, x: i32, z: i32) -> bool {
    let min_x = i64::from(bounds.min_chunk_x) * 16;
    let min_z = i64::from(bounds.min_chunk_z) * 16;
    let max_x = min_x + i64::from(bounds.width) * 16;
    let max_z = min_z + i64::from(bounds.depth) * 16;
    i64::from(x) >= min_x && i64::from(x) < max_x && i64::from(z) >= min_z && i64::from(z) < max_z
}

#[cfg(test)]
mod tests {
    use super::*;

    const CUBES: [bool; 256] = {
        let mut ids = [false; 256];
        ids[1] = true;
        ids[2] = true;
        ids[85] = true;
        ids
    };

    fn scene(bounds: BlockSceneBounds, chunks: Vec<BlockSceneChunk>) -> BlockScene {
        BlockScene::new(bounds, chunks).unwrap()
    }

    fn chunk_with(blocks: &[(u8, u8, u8, u8, u8)]) -> ChunkData {
        let mut data = ChunkData::new();
        for &(x, y, z, id, meta) in blocks {
            data.set(
                x,
                y,
                z,
                BlockData {
                    id,
                    metadata: meta,
                    block_light: 4,
                    sky_light: 7,
                },
            )
            .unwrap();
        }
        data
    }

    fn ray(start: Vec3, direction: Vec3, scene: &BlockScene) -> RayResult {
        scene
            .raycast(start, direction, &|id, _meta| CUBES[id as usize])
            .unwrap()
    }

    #[test]
    fn cactus_ray_and_neighbor_break_match_native() {
        let rays = [
            ([-1.0, 0.75, 0.25], [2.0, 0.75, 0.25]),
            ([-1.0, 0.25, 0.25], [2.0, 0.25, 0.25]),
            ([0.25, 2.0, 0.25], [0.25, -1.0, 0.25]),
            ([0.75, 0.75, -1.0], [0.75, 0.75, 2.0]),
            ([0.5, 0.5, 0.5], [2.0, 0.5, 0.5]),
        ];
        for line in include_str!("../../../tests/fixtures/cactus_ray/native.tsv").lines() {
            let f: Vec<_> = line.split('\t').collect();
            let meta: u8 = f[1].parse().unwrap();
            let ray: usize = f[2].parse().unwrap();
            let world = scene(
                BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
                vec![BlockSceneChunk {
                    x: 0,
                    z: 0,
                    data: chunk_with(&[(0, 0, 0, 81, meta)]),
                }],
            );
            let (a, b) = rays[ray];
            let hit = world
                .raycast_segment_with_shapes(
                    Vec3::new(a[0], a[1], a[2]),
                    Vec3::new(b[0], b[1], b[2]),
                    false,
                    &|id, _| {
                        if id == 81 {
                            RayShape::Cactus
                        } else {
                            RayShape::Unsupported
                        }
                    },
                )
                .unwrap();
            let RayResult::Hit(hit) = hit else {
                panic!("expected hit: {line}")
            };
            assert_eq!(hit.face, f[3].parse().unwrap());
            let p: Vec<f64> = f[4..7].iter().map(|x| x.parse().unwrap()).collect();
            assert_eq!(
                [hit.position.x, hit.position.y, hit.position.z],
                [p[0], p[1], p[2]]
            );
        }
        for line in include_str!("../../../tests/fixtures/cactus_break/native.tsv").lines() {
            let f: Vec<_> = line.split('\t').collect();
            let height: u8 = f[0].parse().unwrap();
            let target: u8 = f[1].parse().unwrap();
            let mut data = ChunkData::new();
            for y in 1..=height {
                data.set(
                    0,
                    y,
                    0,
                    BlockData {
                        id: 81,
                        ..Default::default()
                    },
                )
                .unwrap();
            }
            let mut world = scene(
                BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
                vec![BlockSceneChunk { x: 0, z: 0, data }],
            );
            let hit = BlockHit {
                x: 0,
                y: i32::from(target),
                z: 0,
                face: 0,
                position: Vec3::new(0., 0., 0.),
                kind: BlockHitKind::Cactus,
                id: 81,
                metadata: 0,
            };
            world.break_block(hit, &|_, _| false).unwrap();
            for y in 1..=3 {
                assert_eq!(
                    world.block(0, y, 0).unwrap().unwrap().id,
                    f[(y + 1) as usize].parse().unwrap(),
                    "{line}"
                );
            }
        }
    }

    #[test]
    fn stairs_native_ray_and_break_use_full_selection_cube() {
        let rays = [
            ([-1.0, 0.75, 0.25], [2.0, 0.75, 0.25]),
            ([-1.0, 0.25, 0.25], [2.0, 0.25, 0.25]),
            ([0.25, 2.0, 0.25], [0.25, -1.0, 0.25]),
            ([0.75, 0.75, -1.0], [0.75, 0.75, 2.0]),
            ([0.5, 0.5, 0.5], [2.0, 0.5, 0.5]),
        ];
        for line in include_str!("../../../tests/fixtures/stairs_ray/native.tsv").lines() {
            let f: Vec<_> = line.split('\t').collect();
            let id: u8 = f[0].parse().unwrap();
            let meta: u8 = f[1].parse().unwrap();
            let ray: usize = f[2].parse().unwrap();
            let mut world = scene(
                BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
                vec![BlockSceneChunk {
                    x: 0,
                    z: 0,
                    data: chunk_with(&[(0, 0, 0, id, meta)]),
                }],
            );
            let (a, b) = rays[ray];
            let (a, b) = (Vec3::new(a[0], a[1], a[2]), Vec3::new(b[0], b[1], b[2]));
            let hit = world
                .raycast_segment_with_shapes(a, b, false, &|id, m| {
                    if matches!(id, 53 | 67) && m < 4 {
                        RayShape::Stairs
                    } else {
                        RayShape::Unsupported
                    }
                })
                .unwrap();
            let RayResult::Hit(hit) = hit else {
                panic!("expected stair hit for {line}")
            };
            assert_eq!(hit.face, f[3].parse().unwrap(), "{line}");
            let p: Vec<f64> = f[4..7].iter().map(|x| x.parse().unwrap()).collect();
            assert_eq!(
                [hit.position.x, hit.position.y, hit.position.z],
                [p[0], p[1], p[2]],
                "{line}"
            );
            let edit = world.break_block(hit, &|_, _| false).unwrap();
            assert_eq!(edit.changed, (0, 0, 0));
            assert_eq!(world.block(0, 0, 0).unwrap().unwrap().id, 0);
        }
    }

    #[test]
    fn door_ray_bounds_match_native_fixture_and_raycast() {
        for line in include_str!("../../../tests/fixtures/door_collision/native.tsv").lines() {
            let f: Vec<_> = line.split('\t').collect();
            let meta: u8 = f[1].parse().unwrap();
            let n: Vec<f64> = f[2..].iter().map(|s| s.parse().unwrap()).collect();
            assert_eq!(
                door_bounds(meta, 0, 0, 0),
                Aabb::new([n[0], n[1], n[2]], [n[3], n[4], n[5]])
            );
        }
        let world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk {
                x: 0,
                z: 0,
                data: chunk_with(&[(0, 0, 0, 64, 0)]),
            }],
        );
        let hit = world
            .raycast_segment_with_shapes(
                Vec3::new(-1.0, 0.5, 0.5),
                Vec3::new(2.0, 0.5, 0.5),
                false,
                &|id, _| {
                    if id == 64 {
                        RayShape::Door
                    } else {
                        RayShape::Unsupported
                    }
                },
            )
            .unwrap();
        assert!(matches!(
            hit,
            RayResult::Hit(BlockHit {
                kind: BlockHitKind::Door,
                ..
            })
        ));
    }

    #[test]
    fn ray_hits_all_six_faces_and_reports_the_exact_full_cube_cell() {
        let cases = [
            (Vec3::new(0.5, 12.0, 0.5), Vec3::new(0.0, -1.0, 0.0), 1),
            (Vec3::new(0.5, 8.0, 0.5), Vec3::new(0.0, 1.0, 0.0), 0),
            (Vec3::new(0.5, 10.5, -2.0), Vec3::new(0.0, 0.0, 1.0), 2),
            (Vec3::new(0.5, 10.5, 3.0), Vec3::new(0.0, 0.0, -1.0), 3),
            (Vec3::new(-2.0, 10.5, 0.5), Vec3::new(1.0, 0.0, 0.0), 4),
            (Vec3::new(3.0, 10.5, 0.5), Vec3::new(-1.0, 0.0, 0.0), 5),
        ];
        for (origin, direction, face) in cases {
            let data = chunk_with(&[(0, 10, 0, 1, 0)]);
            let world = scene(
                BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
                vec![BlockSceneChunk { x: 0, z: 0, data }],
            );
            let RayResult::Hit(hit) = ray(origin, direction, &world) else {
                panic!("expected full cube hit")
            };
            assert_eq!(
                (hit.x, hit.y, hit.z, hit.face, hit.id, hit.metadata),
                (0, 10, 0, face, 1, 0)
            );
        }
    }

    #[test]
    fn native_c01_segments_match_faces_ties_open_endpoints_and_unsupported_slab() {
        let cubes = |id, _metadata| id == 1;
        let world_for = |x: i32, y: i32, z: i32, id: u8| {
            let (cx, lx) = split_block_coord(x);
            let (cz, lz) = split_block_coord(z);
            let data = chunk_with(&[(lx, y as u8, lz, id, 0)]);
            scene(
                BlockSceneBounds::new(cx, cz, 1, 1).unwrap(),
                vec![BlockSceneChunk { x: cx, z: cz, data }],
            )
        };
        let faces = [
            (
                Vec3::new(-2.0, 0.5, 0.5),
                Vec3::new(2.0, 0.5, 0.5),
                4,
                [0.0, 0.5, 0.5],
            ),
            (
                Vec3::new(2.0, 0.5, 0.5),
                Vec3::new(-2.0, 0.5, 0.5),
                5,
                [1.0, 0.5, 0.5],
            ),
            (
                Vec3::new(0.5, -2.0, 0.5),
                Vec3::new(0.5, 2.0, 0.5),
                0,
                [0.5, 0.0, 0.5],
            ),
            (
                Vec3::new(0.5, 2.0, 0.5),
                Vec3::new(0.5, -2.0, 0.5),
                1,
                [0.5, 1.0, 0.5],
            ),
            (
                Vec3::new(0.5, 0.5, -2.0),
                Vec3::new(0.5, 0.5, 2.0),
                2,
                [0.5, 0.5, 0.0],
            ),
            (
                Vec3::new(0.5, 0.5, 2.0),
                Vec3::new(0.5, 0.5, -2.0),
                3,
                [0.5, 0.5, 1.0],
            ),
        ];
        let world = world_for(0, 0, 0, 1);
        for (start, end, face, point) in faces {
            let RayResult::Hit(hit) = world.raycast_segment(start, end, &cubes).unwrap() else {
                panic!("expected native full-cube hit")
            };
            assert_eq!((hit.x, hit.y, hit.z, hit.face), (0, 0, 0, face));
            assert_eq!(
                [
                    hit.position.x.to_bits(),
                    hit.position.y.to_bits(),
                    hit.position.z.to_bits()
                ],
                point.map(f64::to_bits)
            );
        }

        assert_eq!(
            world.raycast_segment(Vec3::new(-2.0, 2.0, 0.5), Vec3::new(2.0, 2.0, 0.5), &cubes),
            Ok(RayResult::Miss)
        );

        let tie = world_for(0, 0, 0, 1);
        let RayResult::Hit(hit) = tie
            .raycast_segment(
                Vec3::new(-1.0, -1.0, -1.0),
                Vec3::new(2.0, 2.0, 2.0),
                &cubes,
            )
            .unwrap()
        else {
            panic!("expected native corner hit")
        };
        assert_eq!((hit.x, hit.y, hit.z, hit.face), (0, 0, 0, 4));
        assert_eq!(
            [
                hit.position.x.to_bits(),
                hit.position.y.to_bits(),
                hit.position.z.to_bits()
            ],
            [0_u64; 3]
        );

        let endpoint_world = world_for(0, 0, 0, 1);
        for endpoint in [-f64::EPSILON, 0.0] {
            assert_eq!(
                endpoint_world.raycast_segment(
                    Vec3::new(-2.0, 0.5, 0.5),
                    Vec3::new(endpoint, 0.5, 0.5),
                    &cubes
                ),
                Ok(RayResult::Miss)
            );
        }

        let negative = world_for(-1, 0, 0, 1);
        let RayResult::Hit(hit) = negative
            .raycast_segment(Vec3::new(-2.0, 0.5, 0.5), Vec3::new(2.0, 0.5, 0.5), &cubes)
            .unwrap()
        else {
            panic!("expected negative-coordinate native hit")
        };
        assert_eq!((hit.x, hit.y, hit.z, hit.face), (-1, 0, 0, 4));
        assert_eq!(hit.position.x.to_bits(), (-1.0_f64).to_bits());

        let shapes = |id, metadata| match (id, metadata) {
            (1, 0) => RayShape::FullCube,
            (44, 0) => RayShape::LowerSlab,
            (60, 0) => RayShape::Farmland,
            (8, 0) => RayShape::Liquid,
            _ => RayShape::Unsupported,
        };
        let slab = world_for(0, 0, 0, 44);
        let RayResult::Hit(hit) = slab
            .raycast_segment_with_shapes(
                Vec3::new(-2.0, 0.25, 0.5),
                Vec3::new(2.0, 0.25, 0.5),
                false,
                &shapes,
            )
            .unwrap()
        else {
            panic!("expected native lower-slab hit")
        };
        assert_eq!(
            (hit.x, hit.y, hit.z, hit.face, hit.kind),
            (0, 0, 0, 4, BlockHitKind::LowerSlab)
        );
        let farmland = world_for(0, 0, 0, 60);
        let RayResult::Hit(farmland_hit) = farmland
            .raycast_segment_with_shapes(
                Vec3::new(0.5, 2.0, 0.5),
                Vec3::new(0.5, -1.0, 0.5),
                false,
                &shapes,
            )
            .unwrap()
        else {
            panic!("expected farmland hit")
        };
        let bounds = include_str!("../../../tests/fixtures/seed_use/farmland_bounds.tsv");
        let expected: f64 = bounds
            .lines()
            .nth(1)
            .unwrap()
            .split('\t')
            .nth(5)
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(farmland_hit.kind, BlockHitKind::Farmland);
        assert_eq!(farmland_hit.position.y, expected);
        assert_eq!(
            [
                hit.position.x.to_bits(),
                hit.position.y.to_bits(),
                hit.position.z.to_bits()
            ],
            [0.0_f64.to_bits(), 0.25_f64.to_bits(), 0.5_f64.to_bits()]
        );
        let mut slab_edits = slab.clone();
        assert_eq!(
            slab_edits.break_block(hit, &|_, _| true),
            Err(BlockError::HitNotEditable)
        );
        assert_eq!(slab_edits.revision(), 0);
        assert_eq!(
            slab.raycast_segment(
                Vec3::new(-2.0, 0.25, 0.5),
                Vec3::new(2.0, 0.25, 0.5),
                &cubes,
            ),
            Ok(RayResult::Unsupported(UnsupportedBlock {
                x: 0,
                y: 0,
                z: 0,
                id: 44,
                metadata: 0
            }))
        );

        let liquid = world_for(0, 0, 0, 8);
        assert_eq!(
            liquid.raycast_segment_with_shapes(
                Vec3::new(-2.0, 0.5, 0.5),
                Vec3::new(2.0, 0.5, 0.5),
                false,
                &shapes
            ),
            Ok(RayResult::Miss)
        );
        let RayResult::Hit(hit) = liquid
            .raycast_segment_with_shapes(
                Vec3::new(-2.0, 0.5, 0.5),
                Vec3::new(2.0, 0.5, 0.5),
                true,
                &shapes,
            )
            .unwrap()
        else {
            panic!("expected native stop-on-liquid hit")
        };
        assert_eq!(
            (hit.x, hit.y, hit.z, hit.face, hit.kind),
            (0, 0, 0, 4, BlockHitKind::Liquid)
        );
        assert_eq!(
            [
                hit.position.x.to_bits(),
                hit.position.y.to_bits(),
                hit.position.z.to_bits()
            ],
            [0.0_f64.to_bits(), 0.5_f64.to_bits(), 0.5_f64.to_bits()]
        );
        let mut liquid_edits = liquid.clone();
        assert_eq!(
            liquid_edits.place_block(hit, 1, 0, &|_, _| true),
            Err(BlockError::HitNotEditable)
        );
        assert_eq!(liquid_edits.revision(), 0);

        let range = world_for(5, 0, 0, 1);
        for endpoint in [4.999, 5.0] {
            assert_eq!(
                range.raycast_segment(
                    Vec3::new(0.0, 0.5, 0.5),
                    Vec3::new(endpoint, 0.5, 0.5),
                    &cubes
                ),
                Ok(RayResult::Miss)
            );
        }
        let Ok(RayResult::Hit(hit)) =
            range.raycast_segment(Vec3::new(0.0, 0.5, 0.5), Vec3::new(5.001, 0.5, 0.5), &cubes)
        else {
            panic!("expected hit beyond the exact five-block endpoint")
        };
        assert_eq!((hit.x, hit.y, hit.z, hit.face), (5, 0, 0, 4));
        assert_eq!(
            [
                hit.position.x.to_bits(),
                hit.position.y.to_bits(),
                hit.position.z.to_bits()
            ],
            [
                0x4014_0000_0000_0000,
                0x3fe0_0000_0000_0000,
                0x3fe0_0000_0000_0000
            ]
        );
    }

    #[test]
    fn segment_rejects_a_voxel_path_that_exceeds_the_cell_visit_budget() {
        let data = chunk_with(&[(11, 11, 11, 1, 0)]);
        let world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        );
        assert_eq!(
            world.raycast_segment(
                Vec3::new(0.999, 0.999, 0.999),
                Vec3::new(11.5, 11.5, 11.5),
                &|id, _| id == 1
            ),
            Err(BlockError::RayStepLimit)
        );
    }

    #[test]
    fn ray_supports_negative_world_coordinates_and_rejects_unknown_shapes_explicitly() {
        let data = chunk_with(&[(15, 10, 0, 1, 0), (14, 10, 0, 3, 0)]);
        let world = scene(
            BlockSceneBounds::new(-1, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: -1, z: 0, data }],
        );
        assert!(matches!(
            ray(Vec3::new(2.0, 10.5, 0.5), Vec3::new(-1.0, 0.0, 0.0), &world),
            RayResult::Hit(BlockHit { x: -1, .. })
        ));
        assert!(matches!(
            ray(
                Vec3::new(-1.5, 10.5, 0.5),
                Vec3::new(-1.0, 0.0, 0.0),
                &world
            ),
            RayResult::Unsupported(UnsupportedBlock { x: -2, .. })
        ));
    }

    #[test]
    fn ray_enforces_five_block_reach_ties_misses_and_unloaded_cells() {
        let data = chunk_with(&[(5, 10, 0, 1, 0)]);
        let world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        );
        assert_eq!(
            ray(Vec3::new(0.0, 10.5, 0.5), Vec3::new(1.0, 0.0, 0.0), &world),
            RayResult::Miss
        );
        assert!(matches!(
            world.raycast_segment(
                Vec3::new(0.0, 10.5, 0.5),
                Vec3::new(5.001, 10.5, 0.5),
                &|id, _| CUBES[id as usize]
            ),
            Ok(RayResult::Hit(BlockHit { x: 5, face: 4, .. }))
        ));
        let beyond = chunk_with(&[(6, 10, 0, 1, 0)]);
        let world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk {
                x: 0,
                z: 0,
                data: beyond,
            }],
        );
        assert_eq!(
            ray(Vec3::new(0.0, 10.5, 0.5), Vec3::new(1.0, 0.0, 0.0), &world),
            RayResult::Miss
        );
        assert_eq!(
            ray(Vec3::new(0.0, 10.5, 0.5), Vec3::new(0.0, 1.0, 0.0), &world),
            RayResult::Miss
        );
        assert!(matches!(
            ray(Vec3::new(15.5, 10.5, 0.5), Vec3::new(1.0, 0.0, 0.0), &world),
            RayResult::Miss
        ));
        let partial = scene(
            BlockSceneBounds::new(0, 0, 2, 1).unwrap(),
            vec![BlockSceneChunk {
                x: 0,
                z: 0,
                data: ChunkData::new(),
            }],
        );
        assert!(matches!(
            ray(
                Vec3::new(15.5, 10.5, 0.5),
                Vec3::new(1.0, 0.0, 0.0),
                &partial
            ),
            RayResult::Unloaded { x: 16, .. }
        ));
        assert!(matches!(
            ray(Vec3::new(0.5, 10.5, 0.5), Vec3::new(1.0, 1.0, 0.0), &world),
            RayResult::Miss | RayResult::Hit(_)
        ));
    }

    #[test]
    fn places_supported_inventory_block_variants() {
        for (id, metadata) in [(1, 0), (3, 0), (4, 0), (17, 2), (17, 3), (35, 14)] {
            let data = chunk_with(&[(1, 10, 1, 1, 0)]);
            let mut world = scene(
                BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
                vec![BlockSceneChunk { x: 0, z: 0, data }],
            );
            let hit = BlockHit {
                x: 1,
                y: 10,
                z: 1,
                face: 1,
                position: Vec3::new(1.5, 11.0, 1.5),
                kind: BlockHitKind::FullCube,
                id: 1,
                metadata: 0,
            };
            world.place_block(hit, id, metadata, &|_, _| true).unwrap();
            let placed = world.block(1, 11, 1).unwrap().unwrap();
            assert_eq!((placed.id, placed.metadata), (id, metadata));
        }
    }

    #[test]
    fn torch_placement_matches_native_client_fixture() {
        let rows = include_str!("../../../tests/fixtures/torch_placement/native.tsv");
        for row in rows.lines().filter(|line| !line.starts_with('#')) {
            let fields: Vec<_> = row.split('\t').collect();
            assert_eq!(fields.len(), 13, "{row}");
            let support = fields[1].parse::<u8>().unwrap();
            let face = fields[2].parse::<u8>().unwrap();
            let expected_action = fields[3] == "true";
            let (sx, sy, sz) = (8_u8, 10_u8, 8_u8);
            let mut data = ChunkData::new();
            if support != 0 {
                data.set(
                    sx,
                    sy,
                    sz,
                    BlockData {
                        id: support,
                        ..BlockData::default()
                    },
                )
                .unwrap();
            }
            let mut world = scene(
                BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
                vec![BlockSceneChunk { x: 0, z: 0, data }],
            );
            let hit = BlockHit {
                x: i32::from(sx),
                y: i32::from(sy),
                z: i32::from(sz),
                face,
                position: Vec3::new(8.5, 10.5, 8.5),
                kind: BlockHitKind::FullCube,
                id: support,
                metadata: 0,
            };
            let action = world.place_torch_from_hit(hit, &|id, _| CUBES[id as usize]);
            assert_eq!(action.is_ok(), expected_action, "{row}: {action:?}");
            let target = face_offset(face).map(|(dx, dy, dz)| {
                world.block(i32::from(sx) + dx, i32::from(sy) + dy, i32::from(sz) + dz)
            });
            let placed = target.unwrap().unwrap().unwrap();
            let expected = fields[4];
            assert_eq!(
                format!("{}:{}", placed.id, placed.metadata),
                expected,
                "{row}"
            );
            let (dx, dy, dz) = face_offset(face).unwrap();
            let (lx, ly, lz) = (i32::from(sx) + dx, i32::from(sy) + dy, i32::from(sz) + dz);
            world
                .relight((lx, ly, lz), MAX_RELIGHT_CELLS, |id, _| {
                    (
                        crate::light::opacity_level(id),
                        crate::light::emission_level(id),
                    )
                })
                .unwrap();
            let light_cells = [
                (lx, ly, lz),
                (lx - 1, ly, lz),
                (lx + 1, ly, lz),
                (lx, ly - 1, lz),
                (lx, ly + 1, lz),
                (lx, ly, lz - 1),
                (lx, ly, lz + 1),
            ];
            for (cell, expected) in light_cells.iter().zip(&fields[6..13]) {
                let actual = world
                    .block(cell.0, cell.1, cell.2)
                    .unwrap()
                    .unwrap()
                    .block_light;
                assert_eq!(actual.to_string(), *expected, "{row}; light at {cell:?}");
            }
        }
    }

    #[test]
    fn torch_neighbors_are_removed_only_when_loaded_support_is_lost() {
        for (torch_dx, torch_dy, torch_dz, metadata) in [
            (1, 0, 0, 1),
            (-1, 0, 0, 2),
            (0, 0, 1, 3),
            (0, 0, -1, 4),
            (0, 1, 0, 5),
        ] {
            let (sx, sy, sz) = (8, 10, 8);
            let mut data = ChunkData::new();
            data.set(
                sx,
                sy,
                sz,
                BlockData {
                    id: 1,
                    ..BlockData::default()
                },
            )
            .unwrap();
            data.set(
                (i32::from(sx) + torch_dx) as u8,
                (i32::from(sy) + torch_dy) as u8,
                (i32::from(sz) + torch_dz) as u8,
                BlockData {
                    id: 50,
                    metadata,
                    ..BlockData::default()
                },
            )
            .unwrap();
            let before = scene(
                BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
                vec![BlockSceneChunk { x: 0, z: 0, data }],
            );
            let mut world = before.clone();
            world
                .set_block(sx as i32, sy as i32, sz as i32, BlockData::default())
                .unwrap();
            assert_eq!(
                world.torches_losing_support(
                    &before,
                    &[(sx as i32, sy as i32, sz as i32)],
                    &|id, _| id == 1
                ),
                Ok(vec![(
                    sx as i32 + torch_dx,
                    sy as i32 + torch_dy,
                    sz as i32 + torch_dz
                )])
            );
        }

        let mut data = ChunkData::new();
        data.set(0, 10, 8, BlockData::default()).unwrap();
        data.set(
            15,
            10,
            8,
            BlockData {
                id: 50,
                metadata: 2,
                ..BlockData::default()
            },
        )
        .unwrap();
        let world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        );
        assert_eq!(
            world.torches_losing_support(&world.clone(), &[(0, 10, 8)], &|_, _| false),
            Ok(Vec::new())
        );
    }

    #[test]
    fn torch_support_removal_matches_native_world_light_and_drop_fixture() {
        for row in include_str!("../../../tests/fixtures/torch_support/native.tsv")
            .lines()
            .filter(|line| !line.starts_with('#'))
        {
            let fields: Vec<_> = row.split('\t').collect();
            let metadata: u8 = fields[0].parse().unwrap();
            let support_id: u8 = fields[1].parse().unwrap();
            assert_eq!(fields[2], "0", "native removed torch state: {row}");
            assert_eq!(fields[3], "0,0,0,0,0,0,0", "native resulting light: {row}");
            assert_eq!(fields[4], "1", "native spawned item entity: {row}");
            let (tx, ty, tz) = (8_i32, 10_i32, 8_i32);
            let support = match metadata {
                1 => (tx - 1, ty, tz),
                2 => (tx + 1, ty, tz),
                3 => (tx, ty, tz - 1),
                4 => (tx, ty, tz + 1),
                5 => (tx, ty - 1, tz),
                _ => unreachable!(),
            };
            let mut data = ChunkData::new();
            data.set(
                support.0 as u8,
                support.1 as u8,
                support.2 as u8,
                BlockData {
                    id: support_id,
                    ..BlockData::default()
                },
            )
            .unwrap();
            data.set(
                tx as u8,
                ty as u8,
                tz as u8,
                BlockData {
                    id: 50,
                    metadata,
                    ..BlockData::default()
                },
            )
            .unwrap();
            let before = scene(
                BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
                vec![BlockSceneChunk { x: 0, z: 0, data }],
            );
            let mut after = before.clone();
            after
                .set_block(support.0, support.1, support.2, BlockData::default())
                .unwrap();
            let lost = after
                .torches_losing_support(&before, &[support], &|id, _| id == 1)
                .unwrap();
            assert_eq!(
                lost,
                vec![(tx, ty, tz)],
                "native attachment metadata={metadata}, support={support_id}"
            );
            after
                .apply_block_states(&[(lost[0], BlockData::default())])
                .unwrap();
            for changed in [support, (tx, ty, tz)] {
                after
                    .relight(changed, MAX_RELIGHT_CELLS, |id, _| {
                        (
                            crate::light::opacity_level(id),
                            crate::light::emission_level(id),
                        )
                    })
                    .unwrap();
            }
            assert_eq!(after.block(tx, ty, tz).unwrap().unwrap().block_light, 0);
            for (x, y, z) in [
                (tx - 1, ty, tz),
                (tx + 1, ty, tz),
                (tx, ty - 1, tz),
                (tx, ty + 1, tz),
                (tx, ty, tz - 1),
                (tx, ty, tz + 1),
            ] {
                assert_eq!(
                    after.block(x, y, z).unwrap().unwrap().block_light,
                    0,
                    "{row}"
                );
            }
        }
    }

    #[test]
    fn sapling_raycast_matches_native_axis_probes() {
        let mut rows = include_str!("../../../tests/fixtures/sapling_ray_shape/native.tsv").lines();
        assert!(
            rows.next()
                .unwrap()
                .starts_with("#SAPLING_RAY_SHAPE_NATIVE\t1\t")
        );
        rows.next().unwrap();
        for row in rows {
            let fields: Vec<_> = row.split('\t').collect();
            assert_eq!(fields.len(), 15, "{row}");
            let metadata = fields[0].parse::<u8>().unwrap();
            let numbers: Vec<f64> = fields[1..7]
                .iter()
                .map(|word| f64::from(f32::from_bits(u32::from_str_radix(word, 16).unwrap())))
                .collect();
            let [min_x, min_y, min_z, max_x, max_y, max_z] = numbers[..] else {
                unreachable!()
            };
            let (cx, cy, cz) = (
                (min_x + max_x) * 0.5,
                (min_y + max_y) * 0.5,
                (min_z + max_z) * 0.5,
            );
            let rays = [
                (
                    Vec3::new(min_x - 1.0, cy, cz),
                    Vec3::new(max_x + 1.0, cy, cz),
                ),
                (
                    Vec3::new(max_x + 1.0, cy, cz),
                    Vec3::new(min_x - 1.0, cy, cz),
                ),
                (
                    Vec3::new(cx, min_y - 1.0, cz),
                    Vec3::new(cx, max_y + 1.0, cz),
                ),
                (
                    Vec3::new(cx, max_y + 1.0, cz),
                    Vec3::new(cx, min_y - 1.0, cz),
                ),
                (
                    Vec3::new(cx, cy, min_z - 1.0),
                    Vec3::new(cx, cy, max_z + 1.0),
                ),
                (
                    Vec3::new(cx, cy, max_z + 1.0),
                    Vec3::new(cx, cy, min_z - 1.0),
                ),
            ];
            let mut data = ChunkData::new();
            data.set(
                8,
                10,
                8,
                BlockData {
                    id: 6,
                    metadata,
                    ..BlockData::default()
                },
            )
            .unwrap();
            let world = scene(
                BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
                vec![BlockSceneChunk { x: 0, z: 0, data }],
            );
            for (ray, native) in rays.into_iter().zip(&fields[9..15]) {
                let result = world
                    .raycast_segment_with_shapes(
                        Vec3::new(ray.0.x + 8.0, ray.0.y + 10.0, ray.0.z + 8.0),
                        Vec3::new(ray.1.x + 8.0, ray.1.y + 10.0, ray.1.z + 8.0),
                        false,
                        &|id, _| {
                            if id == 6 {
                                RayShape::Sapling
                            } else {
                                RayShape::Unsupported
                            }
                        },
                    )
                    .unwrap();
                if *native == "miss" {
                    assert_eq!(result, RayResult::Miss, "metadata={metadata}; ray={native}");
                    continue;
                }
                let parts: Vec<_> = native.split(',').collect();
                let RayResult::Hit(hit) = result else {
                    panic!("metadata={metadata}; native hit={native}; Rust={result:?}")
                };
                assert_eq!(hit.kind, BlockHitKind::Sapling, "metadata={metadata}");
                assert_eq!(hit.face, parts[0].parse::<u8>().unwrap(), "{native}");
                let expected = [
                    f64::from_bits(u64::from_str_radix(parts[1], 16).unwrap()) + 8.0,
                    f64::from_bits(u64::from_str_radix(parts[2], 16).unwrap()) + 10.0,
                    f64::from_bits(u64::from_str_radix(parts[3], 16).unwrap()) + 8.0,
                ];
                assert_eq!(
                    [hit.position.x, hit.position.y, hit.position.z],
                    expected,
                    "metadata={metadata}; native={native}"
                );
            }
        }
    }

    #[test]
    fn breaking_sapling_requires_matching_current_state() {
        let mut data = ChunkData::new();
        data.set(
            8,
            10,
            8,
            BlockData {
                id: 6,
                metadata: 2,
                ..BlockData::default()
            },
        )
        .unwrap();
        let mut world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        );
        let hit = BlockHit {
            x: 8,
            y: 10,
            z: 8,
            face: 1,
            position: Vec3::new(8.5, 10.8, 8.5),
            kind: BlockHitKind::Sapling,
            id: 6,
            metadata: 2,
        };
        let mut stale = hit;
        stale.metadata = 1;
        assert!(matches!(
            world.break_block(stale, &|_, _| false),
            Err(BlockError::StaleHit)
        ));
        world.break_block(hit, &|_, _| false).unwrap();
        assert_eq!(world.block(8, 10, 8).unwrap().unwrap().id, 0);
    }

    #[test]
    fn wheat_raycast_matches_native_axis_probes() {
        let mut rows = include_str!("../../../tests/fixtures/wheat_ray/native.tsv").lines();
        assert!(
            rows.next()
                .unwrap()
                .starts_with("#WHEAT_RAY_SHAPE_NATIVE\t1\t")
        );
        rows.next().unwrap();
        for row in rows {
            let fields: Vec<_> = row.split('\t').collect();
            assert_eq!(fields.len(), 15, "{row}");
            let metadata = fields[0].parse::<u8>().unwrap();
            let numbers: Vec<f64> = fields[1..7]
                .iter()
                .map(|word| f64::from(f32::from_bits(u32::from_str_radix(word, 16).unwrap())))
                .collect();
            let [min_x, min_y, min_z, max_x, max_y, max_z] = numbers[..] else {
                unreachable!()
            };
            let (cx, cy, cz) = (
                (min_x + max_x) * 0.5,
                (min_y + max_y) * 0.5,
                (min_z + max_z) * 0.5,
            );
            let rays = [
                (
                    Vec3::new(min_x - 1.0, cy, cz),
                    Vec3::new(max_x + 1.0, cy, cz),
                ),
                (
                    Vec3::new(max_x + 1.0, cy, cz),
                    Vec3::new(min_x - 1.0, cy, cz),
                ),
                (
                    Vec3::new(cx, min_y - 1.0, cz),
                    Vec3::new(cx, max_y + 1.0, cz),
                ),
                (
                    Vec3::new(cx, max_y + 1.0, cz),
                    Vec3::new(cx, min_y - 1.0, cz),
                ),
                (
                    Vec3::new(cx, cy, min_z - 1.0),
                    Vec3::new(cx, cy, max_z + 1.0),
                ),
                (
                    Vec3::new(cx, cy, max_z + 1.0),
                    Vec3::new(cx, cy, min_z - 1.0),
                ),
            ];
            let mut data = ChunkData::new();
            data.set(
                8,
                10,
                8,
                BlockData {
                    id: 59,
                    metadata,
                    ..BlockData::default()
                },
            )
            .unwrap();
            let world = scene(
                BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
                vec![BlockSceneChunk { x: 0, z: 0, data }],
            );
            for (ray, native) in rays.into_iter().zip(&fields[9..15]) {
                let result = world
                    .raycast_segment_with_shapes(
                        Vec3::new(ray.0.x + 8.0, ray.0.y + 10.0, ray.0.z + 8.0),
                        Vec3::new(ray.1.x + 8.0, ray.1.y + 10.0, ray.1.z + 8.0),
                        false,
                        &|id, _| {
                            if id == 59 {
                                RayShape::Wheat
                            } else {
                                RayShape::Unsupported
                            }
                        },
                    )
                    .unwrap();
                if *native == "miss" {
                    assert_eq!(result, RayResult::Miss, "metadata={metadata}; ray={native}");
                    continue;
                }
                let parts: Vec<_> = native.split(',').collect();
                let RayResult::Hit(hit) = result else {
                    panic!("metadata={metadata}; native hit={native}; Rust={result:?}")
                };
                assert_eq!(hit.kind, BlockHitKind::Wheat, "metadata={metadata}");
                assert_eq!(hit.face, parts[0].parse::<u8>().unwrap(), "{native}");
                let expected = [
                    f64::from_bits(u64::from_str_radix(parts[1], 16).unwrap()) + 8.0,
                    f64::from_bits(u64::from_str_radix(parts[2], 16).unwrap()) + 10.0,
                    f64::from_bits(u64::from_str_radix(parts[3], 16).unwrap()) + 8.0,
                ];
                assert_eq!(
                    [hit.position.x, hit.position.y, hit.position.z],
                    expected,
                    "metadata={metadata}; native={native}"
                );
            }
        }
    }

    #[test]
    fn breaking_wheat_requires_matching_current_state() {
        let mut data = ChunkData::new();
        data.set(
            8,
            10,
            8,
            BlockData {
                id: 59,
                metadata: 2,
                ..BlockData::default()
            },
        )
        .unwrap();
        let mut world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        );
        let hit = BlockHit {
            x: 8,
            y: 10,
            z: 8,
            face: 1,
            position: Vec3::new(8.5, 10.8, 8.5),
            kind: BlockHitKind::Wheat,
            id: 59,
            metadata: 2,
        };
        let mut stale = hit;
        stale.metadata = 1;
        assert!(matches!(
            world.break_block(stale, &|_, _| false),
            Err(BlockError::StaleHit)
        ));
        world.break_block(hit, &|_, _| false).unwrap();
        assert_eq!(world.block(8, 10, 8).unwrap().unwrap().id, 0);
    }

    #[test]
    fn torch_raycast_matches_native_axis_probes_and_break_clears_emitted_light() {
        let mut rows = include_str!("../../../tests/fixtures/torch_ray_shape/native.tsv").lines();
        assert!(
            rows.next()
                .unwrap()
                .starts_with("#TORCH_RAY_SHAPE_NATIVE\t1\t")
        );
        rows.next().unwrap();
        for row in rows {
            let fields: Vec<_> = row.split('\t').collect();
            assert_eq!(fields.len(), 15, "{row}");
            let metadata = fields[0].parse::<u8>().unwrap();
            let numbers: Vec<f64> = fields[1..7]
                .iter()
                .map(|word| f64::from(f32::from_bits(u32::from_str_radix(word, 16).unwrap())))
                .collect();
            let [min_x, min_y, min_z, max_x, max_y, max_z] = numbers[..] else {
                unreachable!()
            };
            let (cx, cy, cz) = (
                (min_x + max_x) * 0.5,
                (min_y + max_y) * 0.5,
                (min_z + max_z) * 0.5,
            );
            let rays = [
                (
                    Vec3::new(min_x - 1.0, cy, cz),
                    Vec3::new(max_x + 1.0, cy, cz),
                ),
                (
                    Vec3::new(max_x + 1.0, cy, cz),
                    Vec3::new(min_x - 1.0, cy, cz),
                ),
                (
                    Vec3::new(cx, min_y - 1.0, cz),
                    Vec3::new(cx, max_y + 1.0, cz),
                ),
                (
                    Vec3::new(cx, max_y + 1.0, cz),
                    Vec3::new(cx, min_y - 1.0, cz),
                ),
                (
                    Vec3::new(cx, cy, min_z - 1.0),
                    Vec3::new(cx, cy, max_z + 1.0),
                ),
                (
                    Vec3::new(cx, cy, max_z + 1.0),
                    Vec3::new(cx, cy, min_z - 1.0),
                ),
            ];
            let mut data = ChunkData::new();
            data.set(
                8,
                10,
                8,
                BlockData {
                    id: 50,
                    metadata,
                    ..BlockData::default()
                },
            )
            .unwrap();
            let world = scene(
                BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
                vec![BlockSceneChunk { x: 0, z: 0, data }],
            );
            for (ray, native) in rays.into_iter().zip(&fields[9..15]) {
                let result = world
                    .raycast_segment_with_shapes(
                        Vec3::new(ray.0.x + 8.0, ray.0.y + 10.0, ray.0.z + 8.0),
                        Vec3::new(ray.1.x + 8.0, ray.1.y + 10.0, ray.1.z + 8.0),
                        false,
                        &|id, _| {
                            if id == 50 {
                                RayShape::Torch
                            } else {
                                RayShape::Unsupported
                            }
                        },
                    )
                    .unwrap();
                if *native == "miss" {
                    assert_eq!(result, RayResult::Miss, "metadata={metadata}; ray={native}");
                    continue;
                }
                let parts: Vec<_> = native.split(',').collect();
                let RayResult::Hit(hit) = result else {
                    panic!("metadata={metadata}; native hit={native}; Rust={result:?}")
                };
                assert_eq!(hit.kind, BlockHitKind::Torch, "metadata={metadata}");
                assert_eq!(hit.face, parts[0].parse::<u8>().unwrap(), "{native}");
                let expected = [
                    f64::from_bits(u64::from_str_radix(parts[1], 16).unwrap()) + 8.0,
                    f64::from_bits(u64::from_str_radix(parts[2], 16).unwrap()) + 10.0,
                    f64::from_bits(u64::from_str_radix(parts[3], 16).unwrap()) + 8.0,
                ];
                assert_eq!(
                    [hit.position.x, hit.position.y, hit.position.z],
                    expected,
                    "metadata={metadata}; native={native}"
                );
            }
        }

        let mut data = ChunkData::new();
        data.set(
            8,
            10,
            8,
            BlockData {
                id: 50,
                metadata: 5,
                ..BlockData::default()
            },
        )
        .unwrap();
        let mut world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        );
        let material = |id, _| {
            (
                crate::light::opacity_level(id),
                crate::light::emission_level(id),
            )
        };
        world
            .relight((8, 10, 8), MAX_RELIGHT_CELLS, material)
            .unwrap();
        assert_eq!(world.block(8, 10, 8).unwrap().unwrap().block_light, 14);
        assert_eq!(world.block(9, 10, 8).unwrap().unwrap().block_light, 13);
        let hit = BlockHit {
            x: 8,
            y: 10,
            z: 8,
            face: 1,
            position: Vec3::new(8.5, 10.6, 8.5),
            kind: BlockHitKind::Torch,
            id: 50,
            metadata: 5,
        };
        world.break_block(hit, &|_, _| false).unwrap();
        world
            .relight((8, 10, 8), MAX_RELIGHT_CELLS, material)
            .unwrap();
        assert_eq!(world.block(8, 10, 8).unwrap().unwrap().block_light, 0);
        assert_eq!(world.block(9, 10, 8).unwrap().unwrap().block_light, 0);
    }

    #[test]
    fn edits_are_atomic_validated_and_report_chunks_to_rebuild() {
        let data = chunk_with(&[(15, 10, 8, 1, 0)]);
        let neighbor = chunk_with(&[(0, 10, 8, 3, 0)]);
        let mut world = scene(
            BlockSceneBounds::new(0, 0, 2, 1).unwrap(),
            vec![
                BlockSceneChunk { x: 0, z: 0, data },
                BlockSceneChunk {
                    x: 1,
                    z: 0,
                    data: neighbor,
                },
            ],
        );
        let hit = BlockHit {
            x: 15,
            y: 10,
            z: 8,
            face: 5,
            position: Vec3::new(16.0, 10.5, 8.5),
            kind: BlockHitKind::FullCube,
            id: 1,
            metadata: 0,
        };
        assert_eq!(
            world.place_block(hit, 2, 1, &|id, _| CUBES[id as usize]),
            Err(BlockError::UnsupportedPlacement { id: 2, metadata: 1 })
        );
        assert_eq!(world.block(16, 10, 8).unwrap().unwrap().id, 3);
        assert_eq!(world.revision(), 0);
        assert_eq!(
            world.place_block(hit, 2, 0, &|id, _| CUBES[id as usize]),
            Err(BlockError::TargetOccupied)
        );
        assert_eq!(world.revision(), 0);
        let edit = world.break_block(hit, &|id, _| CUBES[id as usize]).unwrap();
        assert_eq!(edit.revision, 1);
        assert_eq!(edit.changed, (15, 10, 8));
        assert_eq!(edit.dirty_chunks, vec![(0, 0), (1, 0)]);
        let broken = world.block(15, 10, 8).unwrap().unwrap();
        assert_eq!(
            (
                broken.id,
                broken.metadata,
                broken.block_light,
                broken.sky_light
            ),
            (0, 0, 4, 7)
        );
        let other_data = chunk_with(&[(1, 10, 8, 1, 0)]);
        let mut place_world = scene(
            BlockSceneBounds::new(0, 0, 2, 1).unwrap(),
            vec![
                BlockSceneChunk {
                    x: 0,
                    z: 0,
                    data: ChunkData::new(),
                },
                BlockSceneChunk {
                    x: 1,
                    z: 0,
                    data: other_data,
                },
            ],
        );
        let support_hit = BlockHit {
            x: 17,
            y: 10,
            z: 8,
            face: 4,
            position: Vec3::new(17.0, 10.5, 8.5),
            kind: BlockHitKind::FullCube,
            id: 1,
            metadata: 0,
        };
        let edit = place_world
            .place_block(support_hit, 2, 0, &|id, _| CUBES[id as usize])
            .unwrap();
        assert_eq!(edit.revision, 1);
        assert_eq!(place_world.block(16, 10, 8).unwrap().unwrap().id, 2);
        assert_eq!(edit.dirty_chunks, vec![(0, 0), (1, 0)]);
    }

    #[test]
    fn runtime_block_state_batches_are_atomic_and_advance_one_revision() {
        let mut world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk {
                x: 0,
                z: 0,
                data: chunk_with(&[(1, 10, 1, 1, 0)]),
            }],
        );
        let first = BlockData {
            id: 8,
            metadata: 0,
            block_light: 2,
            sky_light: 3,
        };
        let second = BlockData {
            id: 9,
            metadata: 1,
            block_light: 0,
            sky_light: 0,
        };
        assert_eq!(
            world.apply_block_states(&[((1, 10, 1), first), ((16, 10, 1), second),]),
            Err(BlockError::TargetUnloaded { x: 16, y: 10, z: 1 })
        );
        assert_eq!(world.revision(), 0);
        assert_eq!(world.block(1, 10, 1).unwrap().unwrap().id, 1);
        assert_eq!(
            world.apply_block_states(&[((1, 10, 1), first), ((1, 10, 1), second)]),
            Err(BlockError::DuplicateBlockUpdate { x: 1, y: 10, z: 1 })
        );
        assert_eq!(world.revision(), 0);

        let edit = world
            .apply_block_states(&[((1, 10, 1), first), ((2, 10, 1), second)])
            .unwrap()
            .unwrap();
        assert_eq!(edit.changed, (1, 10, 1));
        assert_eq!(edit.additional_changed, vec![(2, 10, 1)]);
        assert_eq!(edit.revision, 1);
        assert_eq!(world.revision(), 1);
        assert_eq!(world.block(1, 10, 1).unwrap(), Some(first));
        assert_eq!(world.block(2, 10, 1).unwrap(), Some(second));
    }

    #[test]
    fn tallgrass_break_removes_supported_variants_and_rejects_stale_hits() {
        for metadata in 0..=2 {
            let mut world = scene(
                BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
                vec![BlockSceneChunk {
                    x: 0,
                    z: 0,
                    data: chunk_with(&[(1, 10, 1, 31, metadata)]),
                }],
            );
            let hit = BlockHit {
                x: 1,
                y: 10,
                z: 1,
                face: 1,
                position: Vec3::new(1.5, 10.8, 1.5),
                kind: BlockHitKind::TallGrass,
                id: 31,
                metadata,
            };
            let supported = |_: u8, _: u8| false;
            world.break_block(hit, &supported).unwrap();
            assert_eq!(world.block(1, 10, 1).unwrap().unwrap().id, 0);
            assert!(matches!(
                world.break_block(hit, &supported),
                Err(BlockError::StaleHit)
            ));
        }
    }

    #[test]
    fn tallgrass_placement_matches_every_captured_action_row() {
        let rows = include_str!("../../../tests/fixtures/block-placement/native.tsv");
        let mut tested = 0;
        for line in rows
            .lines()
            .filter(|line| line.starts_with("target31_side"))
        {
            let fields: Vec<_> = line.split('\t').collect();
            let id: u8 = fields[1].parse().unwrap();
            let metadata: u8 = fields[2].parse().unwrap();
            let x: i32 = fields[3].parse().unwrap();
            let y: i32 = fields[4].parse().unwrap();
            let z: i32 = fields[5].parse().unwrap();
            let face: u8 = fields[6].parse().unwrap();
            let action: bool = fields[9].parse().unwrap();
            assert!(action, "{}", fields[0]);

            let (chunk_x, local_x) = split_block_coord(x);
            let (chunk_z, local_z) = split_block_coord(z);
            let mut chunks = Vec::new();
            for cx in -1..=1 {
                for cz in -1..=1 {
                    chunks.push(BlockSceneChunk {
                        x: cx,
                        z: cz,
                        data: if (cx, cz) == (chunk_x, chunk_z) {
                            chunk_with(&[(local_x, y as u8, local_z, id, metadata)])
                        } else {
                            ChunkData::new()
                        },
                    });
                }
            }
            let mut world = scene(BlockSceneBounds::new(-1, -1, 3, 3).unwrap(), chunks);
            let hit = BlockHit {
                x,
                y,
                z,
                face,
                position: Vec3::new(f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5),
                kind: BlockHitKind::TallGrass,
                id,
                metadata,
            };
            let edit = world.place_from_tallgrass_hit(hit, 1, 0).unwrap();
            let (dx, dy, dz) = face_offset(face).unwrap();
            assert_eq!(edit.changed, (x + dx, y + dy, z + dz), "{}", fields[0]);
            assert_eq!(edit.additional_changed, vec![(x, y, z)], "{}", fields[0]);
            assert_eq!(edit.revision, 1, "{}", fields[0]);
            let expected: Vec<_> = fields[11].split(':').collect();
            let expected_id: u8 = expected[0].parse().unwrap();
            let expected_metadata: u8 = expected[1].parse().unwrap();
            let actual = world.block(x + dx, y + dy, z + dz).unwrap().unwrap();
            assert_eq!(
                (actual.id, actual.metadata),
                (expected_id, expected_metadata),
                "{}",
                fields[0]
            );
            let target_state = fields[23]
                .split(',')
                .find_map(|entry| {
                    let (offset, state) = entry.split_once('=')?;
                    (offset == "0:0:0").then_some(state)
                })
                .unwrap();
            let target_expected: Vec<_> = target_state.split(':').collect();
            let target_expected_id: u8 = target_expected[0].parse().unwrap();
            let target_expected_metadata: u8 = target_expected[1].parse().unwrap();
            let target_actual = world.block(x, y, z).unwrap().unwrap();
            assert_eq!(
                (target_actual.id, target_actual.metadata),
                (target_expected_id, target_expected_metadata),
                "{}",
                fields[0]
            );
            tested += 1;
        }
        assert_eq!(tested, 6);
    }

    #[test]
    fn tallgrass_placement_keeps_target_when_adjacent_cell_is_occupied() {
        let mut world = scene(
            BlockSceneBounds::new(-1, -1, 3, 3).unwrap(),
            vec![
                BlockSceneChunk {
                    x: 0,
                    z: 0,
                    data: chunk_with(&[(0, 10, 0, 31, 0), (0, 9, 0, 2, 0)]),
                },
                BlockSceneChunk {
                    x: -1,
                    z: -1,
                    data: ChunkData::new(),
                },
                BlockSceneChunk {
                    x: -1,
                    z: 0,
                    data: ChunkData::new(),
                },
                BlockSceneChunk {
                    x: -1,
                    z: 1,
                    data: ChunkData::new(),
                },
                BlockSceneChunk {
                    x: 0,
                    z: -1,
                    data: ChunkData::new(),
                },
                BlockSceneChunk {
                    x: 0,
                    z: 1,
                    data: ChunkData::new(),
                },
                BlockSceneChunk {
                    x: 1,
                    z: -1,
                    data: ChunkData::new(),
                },
                BlockSceneChunk {
                    x: 1,
                    z: 0,
                    data: ChunkData::new(),
                },
                BlockSceneChunk {
                    x: 1,
                    z: 1,
                    data: ChunkData::new(),
                },
            ],
        );
        let hit = BlockHit {
            x: 0,
            y: 10,
            z: 0,
            face: 0,
            position: Vec3::new(0.5, 10.0, 0.5),
            kind: BlockHitKind::TallGrass,
            id: 31,
            metadata: 0,
        };
        assert_eq!(
            world.place_from_tallgrass_hit(hit, 1, 0),
            Err(BlockError::TargetOccupied)
        );
        assert_eq!(world.block(0, 10, 0).unwrap().unwrap().id, 31);
        assert_eq!(world.block(0, 9, 0).unwrap().unwrap().id, 2);
        assert_eq!(world.revision(), 0);
    }

    #[test]
    fn corner_edits_mark_diagonal_chunk_dirty_for_neighbor_sampling() {
        let bounds = BlockSceneBounds::new(0, 0, 2, 2).unwrap();
        let mut world = scene(
            bounds,
            vec![
                BlockSceneChunk {
                    x: 0,
                    z: 0,
                    data: chunk_with(&[(15, 10, 15, 1, 0)]),
                },
                BlockSceneChunk {
                    x: 1,
                    z: 0,
                    data: ChunkData::new(),
                },
                BlockSceneChunk {
                    x: 0,
                    z: 1,
                    data: ChunkData::new(),
                },
                BlockSceneChunk {
                    x: 1,
                    z: 1,
                    data: ChunkData::new(),
                },
            ],
        );
        let hit = BlockHit {
            x: 15,
            y: 10,
            z: 15,
            face: 1,
            position: Vec3::new(15.5, 11.0, 15.5),
            kind: BlockHitKind::FullCube,
            id: 1,
            metadata: 0,
        };
        let edit = world.break_block(hit, &|_, _| true).unwrap();
        assert_eq!(edit.dirty_chunks, vec![(0, 0), (0, 1), (1, 0), (1, 1)]);
    }

    #[test]
    fn three_sequential_breaks_keep_each_in_memory_edit_and_advance_revision() {
        let mut world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk {
                x: 0,
                z: 0,
                data: chunk_with(&[(2, 10, 2, 1, 0), (3, 10, 2, 1, 0), (4, 10, 2, 1, 0)]),
            }],
        );
        for (revision, x) in [(1, 2), (2, 3), (3, 4)] {
            let hit = BlockHit {
                x,
                y: 10,
                z: 2,
                face: 1,
                position: Vec3::new(f64::from(x) + 0.5, 11.0, 2.5),
                kind: BlockHitKind::FullCube,
                id: 1,
                metadata: 0,
            };
            let edit = world.break_block(hit, &|_, _| true).unwrap();
            assert_eq!(edit.revision, revision);
            assert_eq!(world.block(x, 10, 2).unwrap().unwrap().id, 0);
        }
        assert_eq!(world.revision(), 3);
    }

    #[test]
    fn placement_rejects_unloaded_and_stale_hits_without_partial_mutation() {
        let data = chunk_with(&[(15, 10, 8, 1, 0)]);
        let mut world = scene(
            BlockSceneBounds::new(0, 0, 2, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        );
        let hit = BlockHit {
            x: 15,
            y: 10,
            z: 8,
            face: 5,
            position: Vec3::new(16.0, 10.5, 8.5),
            kind: BlockHitKind::FullCube,
            id: 1,
            metadata: 0,
        };
        assert!(matches!(
            world.place_block(hit, 2, 0, &|id, _| CUBES[id as usize]),
            Err(BlockError::TargetUnloaded { x: 16, .. })
        ));
        assert_eq!(world.revision(), 0);
        let stale = BlockHit { id: 2, ..hit };
        assert_eq!(
            world.break_block(stale, &|id, _| CUBES[id as usize]),
            Err(BlockError::StaleHit)
        );
        assert_eq!(world.revision(), 0);
    }

    #[test]
    fn placement_at_native_build_height_limit_is_rejected_atomically() {
        let row = include_str!("../../../tests/fixtures/block-placement/native.tsv")
            .lines()
            .find(|line| line.starts_with("place_at_127\t"))
            .expect("C01 native build-height boundary row");
        let fields: Vec<_> = row.split('\t').collect();
        assert_eq!(fields[4], "126");
        assert_eq!(fields[6], "1");
        assert_eq!(fields[9], "false");

        let data = chunk_with(&[(0, 126, 0, 1, 0)]);
        let mut world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        );
        let hit = BlockHit {
            x: 0,
            y: 126,
            z: 0,
            face: 1,
            position: Vec3::new(0.5, 127.0, 0.5),
            kind: BlockHitKind::FullCube,
            id: 1,
            metadata: 0,
        };

        assert_eq!(
            world.place_block(hit, 2, 0, &|id, _| CUBES[id as usize]),
            Err(BlockError::BuildHeightExceeded { y: 127 })
        );
        assert_eq!(world.block(0, 126, 0).unwrap().unwrap().id, 1);
        assert_eq!(world.block(0, 127, 0).unwrap().unwrap().id, 0);
        assert_eq!(world.revision(), 0);
    }

    #[test]
    fn construction_and_rays_reject_invalid_bounds_and_nonfinite_vectors() {
        assert_eq!(
            BlockSceneBounds::new(0, 0, 6, 1),
            Err(BlockError::InvalidBounds)
        );
        let world = scene(BlockSceneBounds::new(0, 0, 1, 1).unwrap(), vec![]);
        assert_eq!(
            world.raycast(
                Vec3::new(f64::NAN, 1.0, 1.0),
                Vec3::new(1.0, 0.0, 0.0),
                &|_, _| true
            ),
            Err(BlockError::InvalidRay)
        );
        assert_eq!(
            world.raycast(
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(0.0, 0.0, 0.0),
                &|_, _| true
            ),
            Err(BlockError::InvalidRay)
        );
    }

    #[test]
    fn scene_keeps_original_height_snapshot_through_atomic_block_edit() {
        let data = ChunkData::new().with_source_height_map([128; 256]);
        let mut scene = BlockScene::new(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk { x: 0, z: 0, data }],
        )
        .unwrap();
        assert_eq!(scene.source_height_map(0, 0), Some(&[128; 256]));
        let block = BlockData {
            id: 1,
            ..BlockData::default()
        };
        scene.apply_block_states(&[((3, 64, 3), block)]).unwrap();
        assert_eq!(scene.source_height_map(0, 0), Some(&[128; 256]));
        assert_eq!(scene.source_height_map(1, 0), None);
    }

    #[test]
    fn relight_queue_limit_is_atomic_and_reports_sorted_dirty_state() {
        let bounds = BlockSceneBounds::new(0, 0, 1, 1).unwrap();
        let mut world = scene(
            bounds,
            vec![BlockSceneChunk {
                x: 0,
                z: 0,
                data: ChunkData::new(),
            }],
        );
        let before = world.clone();
        assert_eq!(
            world.relight((0, 64, 0), 1, |id, _| (if id == 0 { 0 } else { 15 }, 0)),
            Err(RelightError::QueueLimitExceeded { limit: 1 })
        );
        assert_eq!(world.revision(), before.revision());
        assert_eq!(world.block(0, 64, 0), before.block(0, 64, 0));
        assert!(matches!(
            world.relight((0, 64, 0), 0, |_, _| (0, 0)),
            Err(RelightError::InvalidQueueLimit)
        ));
    }

    #[test]
    fn relight_marks_loaded_neighbor_whose_mesh_samples_changed_light() {
        let mut world = scene(
            BlockSceneBounds::new(-1, 0, 2, 1).unwrap(),
            vec![
                BlockSceneChunk {
                    x: -1,
                    z: 0,
                    data: ChunkData::new(),
                },
                BlockSceneChunk {
                    x: 0,
                    z: 0,
                    data: ChunkData::new(),
                },
            ],
        );
        // Relighting x=-2 changes the light at x=-1, whose value can be
        // sampled by the mesh for x=0. Native propagation may also raise the
        // dark all-air light inside chunk 0, so only the pre-existing update
        // at the seam and the dirty set are asserted.
        let result = world
            .relight((-2, 64, 5), MAX_RELIGHT_CELLS, |_, _| (0, 0))
            .unwrap();
        assert!(result.light_updates.iter().any(|(pos, _, _)| pos.0 == -1));
        assert_eq!(result.dirty_chunks, vec![(-1, 0), (0, 0)]);
    }

    #[test]
    fn relight_does_not_schedule_unloaded_neighbor_meshes() {
        let mut world = scene(
            BlockSceneBounds::new(0, 0, 1, 1).unwrap(),
            vec![BlockSceneChunk {
                x: 0,
                z: 0,
                data: ChunkData::new(),
            }],
        );
        let result = world
            .relight((1, 64, 1), MAX_RELIGHT_CELLS, |_, _| (0, 0))
            .unwrap();
        // Columns whose 3x3 chunk footprint leaves this chunk are skipped, so
        // no update or dirty entry may reference an unloaded chunk.
        assert!(!result.light_updates.is_empty());
        assert!(
            result
                .light_updates
                .iter()
                .all(|((x, _, z), _, _)| (0..16).contains(x) && (0..16).contains(z))
        );
        assert_eq!(result.dirty_chunks, vec![(0, 0)]);
    }
}
