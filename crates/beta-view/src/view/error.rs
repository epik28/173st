use std::{error::Error, fmt};

use beta_core::{
    chunk::ChunkError,
    motion::{MAX_WATER_MOTION_CELLS, WaterMotionError},
};

use crate::{MAX_SCENE_CHUNKS, view::mapping::BlockStateKey};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewError {
    InvalidSceneBounds,
    InvalidColliderQuery,
    TooManyWaterCells(usize),
    WaterMotion(WaterMotionError),
    NoSafeSpawn,
    TooManyChunks(usize),
    ChunkOutsideScene { x: i32, z: i32 },
    DuplicateChunk { x: i32, z: i32 },
    DuplicateMapping(BlockStateKey),
    InvalidMetadata(u8),
    InvalidTile(u16),
    InvalidFace(u8),
    InvalidMeshSection(u8),
    MeshLimitExceeded { vertices: usize, indices: usize },
    IndexOverflow,
    InvalidCamera,
    UnsupportedFluid(u8),
    UnsupportedPortal(u8),
    Chunk(ChunkError),
}

impl fmt::Display for ViewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSceneBounds => write!(
                f,
                "scene bounds must be a nonempty rectangle no larger than 5x5 chunks"
            ),
            Self::InvalidColliderQuery => write!(
                f,
                "collider query must be finite and at most 32 blocks per axis"
            ),
            Self::TooManyWaterCells(count) => write!(
                f,
                "water query found {count} cells; limit is {MAX_WATER_MOTION_CELLS}"
            ),
            Self::WaterMotion(error) => write!(f, "water travel: {error:?}"),
            Self::NoSafeSpawn => write!(
                f,
                "scene contains no confirmed full-cube floor with two clear blocks"
            ),
            Self::TooManyChunks(count) => {
                write!(f, "scene has {count} chunks; limit is {MAX_SCENE_CHUNKS}")
            }
            Self::ChunkOutsideScene { x, z } => {
                write!(f, "chunk ({x}, {z}) is outside scene bounds")
            }
            Self::DuplicateChunk { x, z } => write!(f, "duplicate chunk ({x}, {z})"),
            Self::DuplicateMapping(key) => write!(f, "duplicate native mapping for {:?}", key),
            Self::InvalidMetadata(value) => {
                write!(f, "metadata {value} exceeds Beta nibble range 0..=15")
            }
            Self::InvalidTile(value) => write!(f, "atlas tile {value} exceeds 0..=255"),
            Self::InvalidFace(value) => write!(f, "face {value} exceeds 0..=5"),
            Self::InvalidMeshSection(value) => {
                write!(f, "mesh section {value} exceeds 0..=7")
            }
            Self::MeshLimitExceeded { vertices, indices } => write!(
                f,
                "mesh limit exceeded ({vertices} vertices, {indices} indices)"
            ),
            Self::IndexOverflow => write!(f, "mesh vertex index exceeds u32"),
            Self::InvalidCamera => write!(f, "camera parameters are invalid"),
            Self::UnsupportedFluid(id) => write!(f, "block {id} is not a supported fluid"),
            Self::UnsupportedPortal(id) => write!(f, "block {id} is not the portal block 90"),
            Self::Chunk(error) => write!(f, "chunk access: {error}"),
        }
    }
}
impl Error for ViewError {}
impl From<ChunkError> for ViewError {
    fn from(value: ChunkError) -> Self {
        Self::Chunk(value)
    }
}
