//! Bounded block targeting and creative edits over an already-loaded scene.
//!
//! This module owns no file I/O and does not persist edits. Callers provide the
//! native-confirmed set of block states that use full-cube ray geometry.

pub const BLOCK_REACH: f64 = 5.0;
pub const MAX_SCENE_CHUNKS: u8 = 5;
pub const MAX_RAY_STEPS: usize = 32;
/// Maximum number of cells inspected by one bounded relight operation.
pub const MAX_RELIGHT_CELLS: usize = 3 * 3 * 128 * 256;

mod types;

pub(crate) mod edit;
pub(crate) mod raycast;
pub(crate) mod relight;
pub(crate) mod scene;

pub use scene::BlockScene;
pub use types::*;

#[cfg(test)]
mod tests;
