#![forbid(unsafe_code)]

//! Bounded CPU scene, camera, and standard-cube meshing for the Beta 1.7.3 viewer.
//!
//! This crate deliberately does not load files or create a window/GPU device. Callers
//! provide already-validated chunks and mappings produced by the native view oracle.
//! Mesh vertices retain the adjacent block's sky/block light nibbles for each full-cube
//! face and native directional face shade as separate values. This follows the sample
//! position used by the native flat renderer. The viewer applies saved-time scalar
//! brightness to these saved light samples; ambient-occlusion corner sampling remains
//! outside this flat-rendering scope.

mod view;
pub use view::*;

pub mod fluid;
pub mod mob;
mod plant;
pub mod portal;
pub use plant::tall_grass_biome_coords;
mod cactus;
mod crops;
mod door;
mod farmland;
mod fence;
mod ladder;
mod pressure_plate;
mod rail;
mod slab;
mod snow;
mod stairs;
mod torch;

pub const CHUNK_WIDTH: usize = 16;
pub const WORLD_HEIGHT: usize = 128;
pub const MAX_SCENE_CHUNKS: usize = 25;
pub const MAX_SCENE_BLOCKS: usize = MAX_SCENE_CHUNKS * CHUNK_WIDTH * CHUNK_WIDTH * WORLD_HEIGHT;
pub const MAX_MESH_VERTICES: usize = 5_000_000;
pub const MAX_MESH_INDICES: usize = 7_500_000;
/// Native terrain atlas edge in texels (a 16x16 grid of 16x16 tiles).
pub const ATLAS_SIZE: f32 = 256.0;
/// Native terrain tile edge in texels.
pub const TILE_SIZE: f32 = 16.0;
/// Native 0.01 texel inset the pinned cube renderer keeps at the maximum UV.
pub const TILE_INSET: f32 = 0.01;
/// Padded terrain atlas edge in texels: every native 16x16 tile sits centered
/// in a 32x32 cell with an 8 texel gutter cloned from the tile edges.
pub const TERRAIN_ATLAS_DIMENSION: u32 = 512;
/// Padded cell pitch in texels (16 tile texels plus two 8 texel gutters).
pub const TERRAIN_TILE_PITCH_TEXELS: u32 = 32;
/// Gutter width around one native tile in the padded atlas.
pub const TERRAIN_TILE_GUTTER_TEXELS: u32 = 8;
/// Mip levels built for the padded atlas: levels 0..=4 (512 down to 32).
/// Level 4 still has a 2x2 texel cell, the last level where a bilinear tap
/// from the tile content cannot reach the neighbouring cell.
pub const TERRAIN_MIP_LEVELS: u32 = 5;
/// `TERRAIN_ATLAS_DIMENSION` as the f32 used by UV math.
pub const TERRAIN_ATLAS_SIZE: f32 = 512.0;
/// `TERRAIN_TILE_PITCH_TEXELS` as the f32 used by UV math.
pub const TERRAIN_TILE_PITCH: f32 = 32.0;
/// `TERRAIN_TILE_GUTTER_TEXELS` as the f32 used by UV math.
pub const TERRAIN_TILE_GUTTER: f32 = 8.0;

/// UV rectangle `[u0, v0, u1, v1]` of one native terrain tile in the padded
/// atlas: `u0 = (tx*32+8)/512`, `u1 = u0 + (16-0.01)/512` (likewise for `v`).
/// The tile index mapping is unchanged, so face-to-tile associations are the
/// same as in the native atlas.
#[must_use]
pub fn terrain_tile_uv(tile: u16) -> [f32; 4] {
    let tx = f32::from(tile % 16) * TERRAIN_TILE_PITCH + TERRAIN_TILE_GUTTER;
    let ty = f32::from(tile / 16) * TERRAIN_TILE_PITCH + TERRAIN_TILE_GUTTER;
    [
        tx / TERRAIN_ATLAS_SIZE,
        ty / TERRAIN_ATLAS_SIZE,
        (tx + TILE_SIZE - TILE_INSET) / TERRAIN_ATLAS_SIZE,
        (ty + TILE_SIZE - TILE_INSET) / TERRAIN_ATLAS_SIZE,
    ]
}

/// Maps one native-atlas UV into the padded terrain atlas. The tile is
/// selected exactly like the native 16x16 grid (`floor(u*16)`) and the
/// in-tile offset is preserved, so every mesh UV producer keeps its native
/// value while the sampled texel stays inside the same tile.
#[must_use]
pub fn padded_terrain_uv(native: [f32; 2]) -> [f32; 2] {
    native.map(|value| {
        // f64 keeps the native texel coordinate exact: every f32 input, the
        // *256 and *32 scales and the in-tile offset are exact there, so a UV
        // exactly on a texel boundary never rounds into the next texel.
        let texel = f64::from(value) * f64::from(ATLAS_SIZE);
        let tile = (texel / f64::from(TILE_SIZE)).floor().clamp(0.0, 15.0);
        let local = texel - tile * f64::from(TILE_SIZE);
        ((tile * f64::from(TERRAIN_TILE_PITCH) + f64::from(TERRAIN_TILE_GUTTER) + local)
            / f64::from(TERRAIN_ATLAS_SIZE)) as f32
    })
}
pub mod redstone;
