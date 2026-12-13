//! Viewer owner of the shared native random-tick state (`fd.g` + `fd.r`).
//!
//! Earlier this module ran its own coordinate generator
//! (`RandomChunkTicks`) seeded from the world seed and exposed only
//! selection; the caller then applied a homemade grass-only dispatch and
//! stopped after the first edit. TICKS-001-A03 replaces that path: selection
//! (including the cave/weather branches) now happens inside the accepted
//! core `RandomTickState::tick_chunk`, and callbacks are executed through
//! the unified `random_block_runtime` dispatch by `tick_runtime`.
//!
//! This type therefore no longer selects coordinates itself. It wraps the
//! one shared [`RandomTickState`] (LCG `g`, cave cooldown `Q`, world
//! `java.util.Random` `r`) so grass and every other random callback consume
//! exactly the same RNG streams the native `fd.n()` pass would. The viewer
//! seeds all three fields from the loaded world's seed once; that seeding
//! is a viewer input, not a serialized native state, and no snapshot of
//! this state is persisted (SAVE-001 owns persistence).

use beta_core::java_random::JavaRandom;
use beta_core::random_tick::{RandomTickError, RandomTickState, RandomTickWorld, TickOutcome};

/// The shared random-tick state for the viewer's 20 Hz tick runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrassRuntime {
    state: RandomTickState,
}

impl GrassRuntime {
    /// Seed the shared LCG with the world seed truncated to `i32` (the
    /// native `fd.g` is an `int`) and the world `java.util.Random` with the
    /// full `i64` seed, matching the two independent native streams.
    pub fn new(world_seed: i64) -> Self {
        Self {
            state: RandomTickState::new(world_seed as i32, 0, JavaRandom::new(world_seed)),
        }
    }

    /// The shared state consumed by every random-tick callback this tick.
    #[must_use]
    pub const fn state(&self) -> &RandomTickState {
        &self.state
    }

    /// Mutable access for the tick runtime's scheduled-dispatch phase,
    /// whose callbacks share the same world RNG (`fd.r`).
    pub fn state_mut(&mut self) -> &mut RandomTickState {
        &mut self.state
    }

    /// Run the full native `fd.n()` pass for one active chunk (cave,
    /// lightning and rain branches plus the 80 LCG selections). A chunk
    /// that is not loaded is an error from the core driver and leaves this
    /// state untouched; it is never treated as air.
    pub fn tick_chunk<W: RandomTickWorld>(
        &mut self,
        world: &mut W,
        chunk_x: i32,
        chunk_z: i32,
    ) -> Result<TickOutcome, RandomTickError<W::Error>> {
        self.state.tick_chunk(world, chunk_x, chunk_z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::random_tick::{ChunkState, LightKind, Player};
    use std::collections::HashMap;

    #[derive(Default)]
    struct World {
        blocks: HashMap<(i32, i32, i32), u8>,
        loaded: std::collections::BTreeSet<(i32, i32)>,
    }

    impl RandomTickWorld for World {
        type Error = String;
        fn chunk_state(&self, cx: i32, cz: i32) -> ChunkState {
            if self.loaded.contains(&(cx, cz)) {
                ChunkState::Loaded
            } else {
                ChunkState::Unloaded
            }
        }
        fn block(&self, x: i32, y: i32, z: i32) -> Result<u8, String> {
            Ok(*self.blocks.get(&(x, y, z)).unwrap_or(&0))
        }
        fn metadata(&self, _: i32, _: i32, _: i32) -> Result<u8, String> {
            Ok(0)
        }
        fn saved_light(&self, _: i32, _: i32, _: i32) -> Result<u8, String> {
            Ok(15)
        }
        fn light_value(&self, _: LightKind, _: i32, _: i32, _: i32) -> Result<u8, String> {
            Ok(15)
        }
        fn chunk_light(&self, _: LightKind, _: i32, _: i32, _: i32) -> Result<u8, String> {
            Ok(15)
        }
        fn height(&self, _: i32, _: i32) -> Result<i32, String> {
            Ok(64)
        }
        fn biome_can_snow(&self, _: i32, _: i32) -> Result<bool, String> {
            Ok(false)
        }
        fn is_raining(&self) -> bool {
            false
        }
        fn is_thundering(&self) -> bool {
            false
        }
        fn can_lightning_strike_at(&self, _: i32, _: i32, _: i32) -> Result<bool, String> {
            Ok(false)
        }
        fn nearest_player(&self, _: f64, _: f64, _: f64, _: f64) -> Result<Option<Player>, String> {
            Ok(None)
        }
        fn play_sound(
            &mut self,
            _: f64,
            _: f64,
            _: f64,
            _: &str,
            _: f32,
            _: f32,
        ) -> Result<(), String> {
            Ok(())
        }
        fn snow_can_place_at(&self, _: i32, _: i32, _: i32) -> Result<bool, String> {
            Ok(false)
        }
        fn is_solid_block(&self, id: u8) -> bool {
            id != 0
        }
        fn set_block(&mut self, x: i32, y: i32, z: i32, id: u8) -> Result<(), String> {
            self.blocks.insert((x, y, z), id);
            Ok(())
        }
        fn spawn_lightning(&mut self, _: i32, _: i32, _: i32) -> Result<(), String> {
            Ok(())
        }
        fn is_random_tickable(&self, _: u8) -> bool {
            false
        }
        fn has_random_tick_callback(&self, _: u8) -> bool {
            false
        }
        fn dispatch_random_tick(
            &mut self,
            _: u8,
            _: i32,
            _: i32,
            _: i32,
            _: usize,
            _: &mut JavaRandom,
        ) -> Result<(), String> {
            unreachable!("no tickable blocks in this fixture")
        }
    }

    #[test]
    fn seeds_the_shared_lcg_and_world_rng_independently() {
        let runtime = GrassRuntime::new(17);
        assert_eq!(runtime.state().lcg, 17);
        assert_eq!(runtime.state().cave_cooldown, 0);
        assert_eq!(runtime.state().rng.state(), JavaRandom::new(17).state());
    }

    #[test]
    fn tick_chunk_runs_eighty_selections_and_carries_state() {
        let mut world = World {
            loaded: [(0, 0), (1, -1)].into_iter().collect(),
            ..World::default()
        };
        let mut runtime = GrassRuntime::new(17);
        let first = runtime.tick_chunk(&mut world, 0, 0).unwrap();
        assert_eq!(first.selections.len(), 80);
        assert_eq!(first.g_before, 17);
        assert!(
            first
                .selections
                .iter()
                .all(|s| (0..16).contains(&s.x) && (0..128).contains(&s.y))
        );
        let second = runtime.tick_chunk(&mut world, 1, -1).unwrap();
        assert_eq!(second.g_before, first.g_after);
        assert_eq!(second.selections.len(), 80);
        assert!(second.selections.iter().all(|s| (16..32).contains(&s.x)));
    }

    #[test]
    fn unloaded_chunk_refuses_without_advancing_state() {
        let mut world = World::default();
        let mut runtime = GrassRuntime::new(17);
        let before = *runtime.state();
        assert_eq!(
            runtime.tick_chunk(&mut world, 3, 4),
            Err(RandomTickError::UnloadedChunk { cx: 3, cz: 4 })
        );
        assert_eq!(*runtime.state(), before);
    }
}
