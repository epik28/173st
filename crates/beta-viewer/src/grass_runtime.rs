//! Bounded selection of viewer cells for the verified grass callback.
//!
//! Beta selects 80 positions per active chunk every world tick. The viewer
//! owns a fixed snapshot of loaded chunks, rather than the original live
//! player/chunk HashSet, so this module exposes selection only. Its caller
//! applies the verified callback and publishes edits atomically.

use beta_core::random_chunk_tick::{RandomChunkTicks, SELECTIONS_PER_CHUNK};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrassRuntime {
    coordinates: RandomChunkTicks,
}

impl GrassRuntime {
    /// The saved world's seed is repeatable viewer input; it is not a
    /// serialized native `World.p` state and must not be treated as one.
    pub const fn new(world_seed: i64) -> Self {
        Self {
            coordinates: RandomChunkTicks::new(world_seed as i32),
        }
    }

    /// Select every native-shaped position for loaded chunks. The order is the
    /// stable viewer chunk order, not the JVM HashSet iteration order.
    pub fn select(&mut self, chunks: &[(i32, i32)]) -> Vec<(i32, i32, i32)> {
        let mut selected = Vec::with_capacity(chunks.len() * SELECTIONS_PER_CHUNK);
        for &(chunk_x, chunk_z) in chunks {
            for _ in 0..SELECTIONS_PER_CHUNK {
                selected.push(self.coordinates.next_position(chunk_x, chunk_z));
            }
        }
        selected
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_eighty_cells_per_chunk_and_keeps_generator_state() {
        let mut runtime = GrassRuntime::new(17);
        let first = runtime.select(&[(0, 0), (1, -1)]);
        assert_eq!(first.len(), 160);
        assert!(first.iter().take(80).all(|&(x, y, z)| {
            (0..16).contains(&x) && (0..128).contains(&y) && (0..16).contains(&z)
        }));
        assert!(first.iter().skip(80).all(|&(x, y, z)| {
            (16..32).contains(&x) && (0..128).contains(&y) && (-16..0).contains(&z)
        }));
        assert_ne!(first, runtime.select(&[(0, 0), (1, -1)]));
    }
}
