use std::{error::Error, fmt};

use crate::{
    chunk::{ChunkData, ChunkError},
    geometry::{Aabb, Vec3},
};

use super::MAX_SCENE_CHUNKS;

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

    pub(super) fn contains(self, x: i32, z: i32) -> bool {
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
