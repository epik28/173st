//! Full `fd.n()` random-block-tick pass for one active chunk (Beta 1.7.3).
//!
//! For every active chunk the native loop runs, in order: the cave-ambience
//! branch, the lightning branch, the rain/snow branch and finally 80 coordinate
//! selections from the shared `g` LCG. Block callbacks share the separate
//! world `java.util.Random` (`fd.r`). Multi-chunk iteration order is a
//! `HashSet` detail of the JVM and is intentionally not modelled here: the
//! caller supplies exactly one active chunk, so nothing is claimed about the
//! native set order.
//!
//! An unavailable chunk is an explicit error, never an implicit air chunk.

use std::error::Error;
use std::fmt;

use crate::java_random::JavaRandom;

/// Number of coordinate selections performed per active chunk.
pub const SELECTIONS_PER_CHUNK: usize = 80;
/// Snow block id placed by the rain branch (`uu.aT`).
pub const SNOW_BLOCK: u8 = 78;
/// Ice block id placed over water (`uu.aU`).
pub const ICE_BLOCK: u8 = 79;
/// Still water id (`uu.C`), frozen by the rain branch.
pub const STILL_WATER: u8 = 9;

/// Mutable random-tick state shared across chunks: the `g` LCG, the cave
/// ambience cooldown `Q` and the world `java.util.Random` used by callbacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RandomTickState {
    pub lcg: i32,
    pub cave_cooldown: i32,
    pub rng: JavaRandom,
}

impl RandomTickState {
    #[must_use]
    pub const fn new(lcg: i32, cave_cooldown: i32, rng: JavaRandom) -> Self {
        Self {
            lcg,
            cave_cooldown,
            rng,
        }
    }

    /// Snapshot of the three native fields.
    #[must_use]
    pub const fn snapshot(&self) -> RandomTickSnapshot {
        RandomTickSnapshot {
            lcg: self.lcg,
            cave_cooldown: self.cave_cooldown,
            java_random_state: self.rng.state(),
        }
    }

    /// Restore from a snapshot; `from_state` keeps only the 48 meaningful bits.
    pub fn restore(&mut self, snapshot: RandomTickSnapshot) {
        self.lcg = snapshot.lcg;
        self.cave_cooldown = snapshot.cave_cooldown;
        self.rng = JavaRandom::from_state(snapshot.java_random_state);
    }

    /// Run one native `fd.n()` pass over the single active chunk `(cx, cz)`.
    ///
    /// The returned draw list contains the cave/lightning/rain draws in native
    /// order. Draws made by block callbacks belong to the callback
    /// implementation and are not part of this list.
    pub fn tick_chunk<W: RandomTickWorld>(
        &mut self,
        world: &mut W,
        cx: i32,
        cz: i32,
    ) -> Result<TickOutcome, RandomTickError<W::Error>> {
        if world.chunk_state(cx, cz) != ChunkState::Loaded {
            return Err(RandomTickError::UnloadedChunk { cx, cz });
        }
        let g_before = self.lcg;
        let mut draws = Vec::new();
        if self.cave_cooldown > 0 {
            self.cave_cooldown -= 1;
        }
        let chunk_x = cx.wrapping_mul(16);
        let chunk_z = cz.wrapping_mul(16);

        if self.cave_cooldown == 0 {
            self.cave_branch(world, chunk_x, chunk_z, &mut draws)?;
        }
        self.lightning_branch(world, chunk_x, chunk_z, &mut draws)?;
        self.rain_branch(world, chunk_x, chunk_z, &mut draws)?;

        let mut selections = Vec::with_capacity(SELECTIONS_PER_CHUNK);
        for index in 0..SELECTIONS_PER_CHUNK {
            let g_before = self.lcg;
            let g_after = self.advance();
            let bits = g_after >> 2;
            let lx = bits & 15;
            let lz = (bits >> 8) & 15;
            let ly = (bits >> 16) & 127;
            let x = chunk_x.wrapping_add(lx);
            let z = chunk_z.wrapping_add(lz);
            let id = world.block(x, ly, z)?;
            let tickable = world.is_random_tickable(id);
            let callback = tickable && world.has_random_tick_callback(id);
            selections.push(Selection {
                index,
                g_before,
                g_after,
                x,
                y: ly,
                z,
                id,
                tickable,
                callback,
            });
            if tickable {
                world.dispatch_random_tick(id, x, ly, z, index, &mut self.rng)?;
            }
        }

        Ok(TickOutcome {
            g_before,
            g_after: self.lcg,
            cave_cooldown: self.cave_cooldown,
            draws,
            selections,
        })
    }

    fn cave_branch<W: RandomTickWorld>(
        &mut self,
        world: &mut W,
        chunk_x: i32,
        chunk_z: i32,
        draws: &mut Vec<Draw>,
    ) -> Result<(), RandomTickError<W::Error>> {
        let bits = self.advance() >> 2;
        world.observe_lcg(self.lcg);
        let lx = bits & 15;
        let lz = (bits >> 8) & 15;
        let ly = (bits >> 16) & 127;
        let x = chunk_x.wrapping_add(lx);
        let z = chunk_z.wrapping_add(lz);
        if world.block(x, ly, z)? != 0 {
            return Ok(());
        }
        let saved = world.saved_light(x, ly, z)?;
        let roll = self.draw_int(DrawScope::Cave, 8, draws);
        if i32::from(saved) > roll {
            return Ok(());
        }
        let light = world.light_value(LightKind::Sky, x, ly, z)?;
        if light != 0 {
            return Ok(());
        }
        let center = [f64::from(x) + 0.5, f64::from(ly) + 0.5, f64::from(z) + 0.5];
        let Some(player) = world.nearest_player(center[0], center[1], center[2], 8.0)? else {
            return Ok(());
        };
        if player.distance(center) <= 4.0 {
            return Ok(());
        }
        let pitch = 0.8_f32 + self.draw_float(DrawScope::Cave, draws) * 0.2_f32;
        world.play_sound(
            center[0],
            center[1],
            center[2],
            "ambient.cave.cave",
            0.7_f32,
            pitch,
        )?;
        let next = self.draw_int(DrawScope::Cave, 12000, draws);
        self.cave_cooldown = next + 6000;
        Ok(())
    }

    fn lightning_branch<W: RandomTickWorld>(
        &mut self,
        world: &mut W,
        chunk_x: i32,
        chunk_z: i32,
        draws: &mut Vec<Draw>,
    ) -> Result<(), RandomTickError<W::Error>> {
        let roll = self.draw_int(DrawScope::Lightning, 100000, draws);
        if roll != 0 || !world.is_raining() || !world.is_thundering() {
            return Ok(());
        }
        let bits = self.advance() >> 2;
        world.observe_lcg(self.lcg);
        let x = chunk_x.wrapping_add(bits & 15);
        let z = chunk_z.wrapping_add((bits >> 8) & 15);
        let y = world.height(x, z)?;
        if world.can_lightning_strike_at(x, y, z)? {
            world.spawn_lightning(x, y, z)?;
        }
        Ok(())
    }

    fn rain_branch<W: RandomTickWorld>(
        &mut self,
        world: &mut W,
        chunk_x: i32,
        chunk_z: i32,
        draws: &mut Vec<Draw>,
    ) -> Result<(), RandomTickError<W::Error>> {
        let roll = self.draw_int(DrawScope::Rain, 16, draws);
        if roll != 0 {
            return Ok(());
        }
        let bits = self.advance() >> 2;
        world.observe_lcg(self.lcg);
        let lx = bits & 15;
        let lz = (bits >> 8) & 15;
        let x = chunk_x.wrapping_add(lx);
        let z = chunk_z.wrapping_add(lz);
        let y = world.height(x, z)?;
        if !world.biome_can_snow(x, z)?
            || !(0..128).contains(&y)
            || world.chunk_light(LightKind::Block, x, y, z)? >= 10
        {
            return Ok(());
        }
        let below = world.block(x, y.wrapping_sub(1), z)?;
        let at = world.block(x, y, z)?;
        if world.is_raining()
            && at == 0
            && world.snow_can_place_at(x, y, z)?
            && below != 0
            && below != ICE_BLOCK
            && world.is_solid_block(below)
        {
            world.set_block(x, y, z, SNOW_BLOCK)?;
        }
        if below == STILL_WATER && world.metadata(x, y.wrapping_sub(1), z)? == 0 {
            world.set_block(x, y.wrapping_sub(1), z, ICE_BLOCK)?;
        }
        Ok(())
    }

    fn advance(&mut self) -> i32 {
        self.lcg = self.lcg.wrapping_mul(3).wrapping_add(1_013_904_223);
        self.lcg
    }

    fn draw_int(&mut self, scope: DrawScope, bound: i32, draws: &mut Vec<Draw>) -> i32 {
        let value = self
            .rng
            .next_int_bound(bound)
            .expect("native random bound is positive");
        draws.push(Draw::NextInt {
            scope,
            bound,
            value,
        });
        value
    }

    fn draw_float(&mut self, scope: DrawScope, draws: &mut Vec<Draw>) -> f32 {
        let value = self.rng.next_float();
        draws.push(Draw::NextFloat {
            scope,
            bits: value.to_bits(),
        });
        value
    }
}

/// Persisted random-tick state (the queue part lives in
/// [`crate::tick_queue::TickSnapshot`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RandomTickSnapshot {
    pub lcg: i32,
    pub cave_cooldown: i32,
    pub java_random_state: u64,
}

/// Explicit chunk availability: a missing chunk is never treated as air.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChunkState {
    Loaded,
    Unloaded,
}

/// Light kinds of `eb`: sky light and block light.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightKind {
    Sky,
    Block,
}

/// A player position used by the cave-ambience distance check.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Player {
    pub position: [f64; 3],
}

impl Player {
    /// Native `gs.g(DDD)`: Euclidean distance from the player to `point`.
    #[must_use]
    pub fn distance(&self, point: [f64; 3]) -> f64 {
        let dx = self.position[0] - point[0];
        let dy = self.position[1] - point[1];
        let dz = self.position[2] - point[2];
        (dx * dx + dy * dy + dz * dz).sqrt()
    }
}

/// World operations reached by `fd.n()`. Implementations must keep block,
/// light and metadata reads inside the active chunk and report unavailable
/// data as errors rather than air.
pub trait RandomTickWorld {
    type Error;

    fn chunk_state(&self, cx: i32, cz: i32) -> ChunkState;
    fn block(&self, x: i32, y: i32, z: i32) -> Result<u8, Self::Error>;
    fn metadata(&self, x: i32, y: i32, z: i32) -> Result<u8, Self::Error>;
    /// Native `fd.m(III)`: saved light value at the position.
    fn saved_light(&self, x: i32, y: i32, z: i32) -> Result<u8, Self::Error>;
    /// Native `fd.a(eb, III)`: saved light value of one light kind.
    fn light_value(&self, kind: LightKind, x: i32, y: i32, z: i32) -> Result<u8, Self::Error>;
    /// Native `lm.a(eb, III)`: light stored in the chunk.
    fn chunk_light(&self, kind: LightKind, x: i32, y: i32, z: i32) -> Result<u8, Self::Error>;
    fn height(&self, x: i32, z: i32) -> Result<i32, Self::Error>;
    fn biome_can_snow(&self, x: i32, z: i32) -> Result<bool, Self::Error>;
    fn is_raining(&self) -> bool;
    fn is_thundering(&self) -> bool;
    fn can_lightning_strike_at(&self, x: i32, y: i32, z: i32) -> Result<bool, Self::Error>;
    fn nearest_player(
        &self,
        x: f64,
        y: f64,
        z: f64,
        radius: f64,
    ) -> Result<Option<Player>, Self::Error>;
    fn play_sound(
        &mut self,
        x: f64,
        y: f64,
        z: f64,
        sound: &str,
        volume: f32,
        pitch: f32,
    ) -> Result<(), Self::Error>;
    /// Native `Block.canPlaceBlockAt` for the snow block at this position.
    fn snow_can_place_at(&self, x: i32, y: i32, z: i32) -> Result<bool, Self::Error>;
    /// Native `material.c()` for the block id.
    fn is_solid_block(&self, id: u8) -> bool;
    fn set_block(&mut self, x: i32, y: i32, z: i32, id: u8) -> Result<(), Self::Error>;
    fn spawn_lightning(&mut self, x: i32, y: i32, z: i32) -> Result<(), Self::Error>;
    /// Native `uu.n[id]`.
    fn is_random_tickable(&self, id: u8) -> bool;
    /// Native `uu.m[id] != null` for a tickable id.
    fn has_random_tick_callback(&self, id: u8) -> bool;
    /// Execute `uu.m[id].a(fd, x, y, z, r)`. `selection` is the 0-based index in
    /// this chunk's 80-selection loop, for tracing only.
    fn dispatch_random_tick(
        &mut self,
        id: u8,
        x: i32,
        y: i32,
        z: i32,
        selection: usize,
        rng: &mut JavaRandom,
    ) -> Result<(), Self::Error>;
    /// Optional tracing hook: called after every branch LCG advance. It has no
    /// native counterpart and must not change behaviour.
    fn observe_lcg(&mut self, _lcg: i32) {}
}

/// One selection of the native 80-iteration loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub index: usize,
    pub g_before: i32,
    pub g_after: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub id: u8,
    pub tickable: bool,
    pub callback: bool,
}

/// One RNG draw made by the cave/lightning/rain branches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Draw {
    NextInt {
        scope: DrawScope,
        bound: i32,
        value: i32,
    },
    NextFloat {
        scope: DrawScope,
        bits: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawScope {
    Cave,
    Lightning,
    Rain,
}

/// Result of one `fd.n()` pass over one chunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TickOutcome {
    pub g_before: i32,
    pub g_after: i32,
    pub cave_cooldown: i32,
    pub draws: Vec<Draw>,
    pub selections: Vec<Selection>,
}

/// Errors of one random-tick pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RandomTickError<E> {
    UnloadedChunk { cx: i32, cz: i32 },
    World(E),
}

impl<E: fmt::Display> fmt::Display for RandomTickError<E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnloadedChunk { cx, cz } => {
                write!(formatter, "active chunk ({cx}, {cz}) is not loaded")
            }
            Self::World(error) => write!(formatter, "random tick world error: {error}"),
        }
    }
}

impl<E: Error + 'static> Error for RandomTickError<E> {}

impl<E> From<E> for RandomTickError<E> {
    fn from(error: E) -> Self {
        Self::World(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct World {
        blocks: HashMap<(i32, i32, i32), u8>,
        tickable: bool,
        callback_draws: Vec<i32>,
    }

    impl RandomTickWorld for World {
        type Error = ();
        fn chunk_state(&self, _: i32, _: i32) -> ChunkState {
            ChunkState::Loaded
        }
        fn block(&self, x: i32, y: i32, z: i32) -> Result<u8, ()> {
            Ok(*self.blocks.get(&(x, y, z)).unwrap_or(&0))
        }
        fn metadata(&self, _: i32, _: i32, _: i32) -> Result<u8, ()> {
            Ok(0)
        }
        fn saved_light(&self, _: i32, _: i32, _: i32) -> Result<u8, ()> {
            Ok(15)
        }
        fn light_value(&self, _: LightKind, _: i32, _: i32, _: i32) -> Result<u8, ()> {
            Ok(15)
        }
        fn chunk_light(&self, _: LightKind, _: i32, _: i32, _: i32) -> Result<u8, ()> {
            Ok(15)
        }
        fn height(&self, _: i32, _: i32) -> Result<i32, ()> {
            Ok(64)
        }
        fn biome_can_snow(&self, _: i32, _: i32) -> Result<bool, ()> {
            Ok(false)
        }
        fn is_raining(&self) -> bool {
            false
        }
        fn is_thundering(&self) -> bool {
            false
        }
        fn can_lightning_strike_at(&self, _: i32, _: i32, _: i32) -> Result<bool, ()> {
            Ok(false)
        }
        fn nearest_player(&self, _: f64, _: f64, _: f64, _: f64) -> Result<Option<Player>, ()> {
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
        ) -> Result<(), ()> {
            Ok(())
        }
        fn snow_can_place_at(&self, _: i32, _: i32, _: i32) -> Result<bool, ()> {
            Ok(false)
        }
        fn is_solid_block(&self, id: u8) -> bool {
            id != 0
        }
        fn set_block(&mut self, x: i32, y: i32, z: i32, id: u8) -> Result<(), ()> {
            self.blocks.insert((x, y, z), id);
            Ok(())
        }
        fn spawn_lightning(&mut self, _: i32, _: i32, _: i32) -> Result<(), ()> {
            Ok(())
        }
        fn is_random_tickable(&self, _: u8) -> bool {
            self.tickable
        }
        fn has_random_tick_callback(&self, _: u8) -> bool {
            self.tickable
        }
        fn dispatch_random_tick(
            &mut self,
            _: u8,
            _: i32,
            _: i32,
            _: i32,
            _: usize,
            rng: &mut JavaRandom,
        ) -> Result<(), ()> {
            self.callback_draws.push(rng.next_int_bound(37).unwrap());
            Ok(())
        }
    }

    #[test]
    fn missing_chunk_is_an_error_not_air() {
        struct Missing;
        impl RandomTickWorld for Missing {
            type Error = ();
            fn chunk_state(&self, _: i32, _: i32) -> ChunkState {
                ChunkState::Unloaded
            }
            fn block(&self, _: i32, _: i32, _: i32) -> Result<u8, ()> {
                unreachable!("unloaded chunk must not be read")
            }
            fn metadata(&self, _: i32, _: i32, _: i32) -> Result<u8, ()> {
                unreachable!()
            }
            fn saved_light(&self, _: i32, _: i32, _: i32) -> Result<u8, ()> {
                unreachable!()
            }
            fn light_value(&self, _: LightKind, _: i32, _: i32, _: i32) -> Result<u8, ()> {
                unreachable!()
            }
            fn chunk_light(&self, _: LightKind, _: i32, _: i32, _: i32) -> Result<u8, ()> {
                unreachable!()
            }
            fn height(&self, _: i32, _: i32) -> Result<i32, ()> {
                unreachable!()
            }
            fn biome_can_snow(&self, _: i32, _: i32) -> Result<bool, ()> {
                unreachable!()
            }
            fn is_raining(&self) -> bool {
                unreachable!()
            }
            fn is_thundering(&self) -> bool {
                unreachable!()
            }
            fn can_lightning_strike_at(&self, _: i32, _: i32, _: i32) -> Result<bool, ()> {
                unreachable!()
            }
            fn nearest_player(&self, _: f64, _: f64, _: f64, _: f64) -> Result<Option<Player>, ()> {
                unreachable!()
            }
            fn play_sound(
                &mut self,
                _: f64,
                _: f64,
                _: f64,
                _: &str,
                _: f32,
                _: f32,
            ) -> Result<(), ()> {
                unreachable!()
            }
            fn snow_can_place_at(&self, _: i32, _: i32, _: i32) -> Result<bool, ()> {
                unreachable!()
            }
            fn is_solid_block(&self, _: u8) -> bool {
                unreachable!()
            }
            fn set_block(&mut self, _: i32, _: i32, _: i32, _: u8) -> Result<(), ()> {
                unreachable!()
            }
            fn spawn_lightning(&mut self, _: i32, _: i32, _: i32) -> Result<(), ()> {
                unreachable!()
            }
            fn is_random_tickable(&self, _: u8) -> bool {
                unreachable!()
            }
            fn has_random_tick_callback(&self, _: u8) -> bool {
                unreachable!()
            }
            fn dispatch_random_tick(
                &mut self,
                _: u8,
                _: i32,
                _: i32,
                _: i32,
                _: usize,
                _: &mut JavaRandom,
            ) -> Result<(), ()> {
                unreachable!()
            }
        }
        let mut state = RandomTickState::new(0, 2, JavaRandom::new(0));
        assert_eq!(
            state.tick_chunk(&mut Missing, 3, 4),
            Err(RandomTickError::UnloadedChunk { cx: 3, cz: 4 })
        );
        assert_eq!(state.lcg, 0);
    }

    #[test]
    fn eighty_selections_share_the_lcg_and_callbacks_share_the_rng() {
        let mut world = World {
            tickable: true,
            ..World::default()
        };
        let mut state = RandomTickState::new(7, 2, JavaRandom::new(11));
        let outcome = state.tick_chunk(&mut world, 0, 0).unwrap();
        assert_eq!(outcome.selections.len(), 80);
        assert_eq!(outcome.g_before, 7);
        let mut expected = 7;
        for selection in &outcome.selections {
            assert_eq!(selection.g_before, expected);
            expected = expected.wrapping_mul(3).wrapping_add(1_013_904_223);
            assert_eq!(selection.g_after, expected);
            assert!(selection.tickable && selection.callback);
        }
        assert_eq!(outcome.g_after, expected);
        assert_eq!(outcome.cave_cooldown, 1);
        // Two weather draws plus one draw per selection.
        assert_eq!(outcome.draws.len(), 2);
        assert_eq!(world.callback_draws.len(), 80);
        let mut rng = JavaRandom::new(11);
        rng.next_int_bound(100000).unwrap();
        rng.next_int_bound(16).unwrap();
        for value in &world.callback_draws {
            assert_eq!(*value, rng.next_int_bound(37).unwrap());
        }
    }
}
