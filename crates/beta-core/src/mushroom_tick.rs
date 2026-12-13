//! Native mushroom growth tick (`tl.a`) of Beta 1.7.3 for block ids 39/40.
//!
//! Mirrors the bytecode exactly: a `nextInt(100)` gate, the target offsets
//! (`nextInt(3)-1`, `nextInt(2)-nextInt(2)`, `nextInt(3)-1`), the air and
//! `tl.g` growth checks (y range, saved light below 13, opaque block below),
//! the two dead recomputation draws of the native local `x`/`z`, a repeated
//! check, and finally `fd.f` placement. Every query, draw and edit is returned
//! as an ordered [`MushroomEvent`] for parity probes. An unsupported world
//! query is an error from the supplied [`MushroomWorld`], never air.

use crate::java_random::JavaRandom;

pub type Position = (i32, i32, i32);

pub const BROWN_MUSHROOM_ID: u8 = 39;
pub const RED_MUSHROOM_ID: u8 = 40;

/// Native `uu.o[id]` opaque table used by `tl.d(int)` for the support check.
#[must_use]
pub const fn is_opaque(id: u8) -> bool {
    matches!(
        id,
        1 | 2
            | 3
            | 4
            | 5
            | 7
            | 12
            | 13
            | 14
            | 15
            | 16
            | 17
            | 18
            | 19
            | 21
            | 22
            | 23
            | 24
            | 25
            | 35
            | 41
            | 42
            | 45
            | 46
            | 47
            | 48
            | 49
            | 54
            | 56
            | 57
            | 58
            | 61
            | 62
            | 73
            | 74
            | 80
            | 82
            | 84
            | 86
            | 87
            | 88
            | 89
            | 91
            | 95
    )
}

/// World surface used by the native mushroom tick (`fd.d`, `fd.m`, `fd.a`,
/// `fd.f` of the bounded oracle).
pub trait MushroomWorld {
    type Error;
    fn block_id(&self, pos: Position) -> Result<u8, Self::Error>;
    fn is_air(&self, pos: Position) -> Result<bool, Self::Error>;
    /// Native `fd.m(int,int,int)` saved light value at a position.
    fn saved_light(&self, pos: Position) -> Result<u8, Self::Error>;
    fn set_block(&mut self, pos: Position, id: u8) -> Result<bool, Self::Error>;
}

/// One ordered interaction of the native tick with world or RNG.
#[derive(Debug, Clone, PartialEq)]
pub enum MushroomEvent {
    DrawInt {
        bound: i32,
        value: i32,
    },
    IsAir {
        position: Position,
        air: bool,
    },
    SavedLight {
        position: Position,
        value: u8,
    },
    Block {
        position: Position,
        id: u8,
    },
    SetBlock {
        position: Position,
        id: u8,
        accepted: bool,
    },
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MushroomOutcome {
    pub events: Vec<MushroomEvent>,
}

fn draw_int(rng: &mut JavaRandom, bound: i32, events: &mut Vec<MushroomEvent>) -> i32 {
    let value = rng
        .next_int_bound(bound)
        .expect("native mushroom draw bound is positive by construction");
    events.push(MushroomEvent::DrawInt { bound, value });
    value
}

/// Native `tl.g(fd,x,y,z)`: in-range y, saved light below 13, opaque below.
fn can_grow<W: MushroomWorld>(
    world: &W,
    pos: Position,
    events: &mut Vec<MushroomEvent>,
) -> Result<bool, W::Error> {
    if pos.1 < 0 || pos.1 >= 128 {
        return Ok(false);
    }
    let light = world.saved_light(pos)?;
    events.push(MushroomEvent::SavedLight {
        position: pos,
        value: light,
    });
    if light >= 13 {
        return Ok(false);
    }
    let below = (pos.0, pos.1.wrapping_sub(1), pos.2);
    let below_id = world.block_id(below)?;
    events.push(MushroomEvent::Block {
        position: below,
        id: below_id,
    });
    Ok(is_opaque(below_id))
}

fn is_air<W: MushroomWorld>(
    world: &W,
    pos: Position,
    events: &mut Vec<MushroomEvent>,
) -> Result<bool, W::Error> {
    let air = world.is_air(pos)?;
    events.push(MushroomEvent::IsAir { position: pos, air });
    Ok(air)
}

/// The native mushroom random tick `tl.a(fd,x,y,z,Random)` for `id` 39 or 40.
pub fn tick<W: MushroomWorld>(
    world: &mut W,
    pos: Position,
    id: u8,
    rng: &mut JavaRandom,
) -> Result<MushroomOutcome, W::Error> {
    debug_assert!(id == BROWN_MUSHROOM_ID || id == RED_MUSHROOM_ID);
    let mut events = Vec::new();
    if draw_int(rng, 100, &mut events) != 0 {
        return Ok(MushroomOutcome { events });
    }
    let (x, y, z) = pos;
    let tx = x
        .wrapping_add(draw_int(rng, 3, &mut events))
        .wrapping_sub(1);
    let ty = y
        .wrapping_add(draw_int(rng, 2, &mut events))
        .wrapping_sub(draw_int(rng, 2, &mut events));
    let tz = z
        .wrapping_add(draw_int(rng, 3, &mut events))
        .wrapping_sub(1);
    let target = (tx, ty, tz);
    if !(is_air(world, target, &mut events)? && can_grow(world, target, &mut events)?) {
        return Ok(MushroomOutcome { events });
    }
    // Native dead recomputation of the local x/z: the draws happen, the
    // results are overwritten locals that are never read again.
    let _recomputed_x = x
        .wrapping_add(draw_int(rng, 3, &mut events))
        .wrapping_sub(1);
    let _recomputed_z = z
        .wrapping_add(draw_int(rng, 3, &mut events))
        .wrapping_sub(1);
    if !(is_air(world, target, &mut events)? && can_grow(world, target, &mut events)?) {
        return Ok(MushroomOutcome { events });
    }
    let accepted = world.set_block(target, id)?;
    events.push(MushroomEvent::SetBlock {
        position: target,
        id,
        accepted,
    });
    Ok(MushroomOutcome { events })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct MockWorld {
        blocks: HashMap<Position, u8>,
        light: u8,
    }

    impl MushroomWorld for MockWorld {
        type Error = ();
        fn block_id(&self, pos: Position) -> Result<u8, ()> {
            Ok(*self.blocks.get(&pos).unwrap_or(&0))
        }
        fn is_air(&self, pos: Position) -> Result<bool, ()> {
            Ok(self.block_id(pos)? == 0)
        }
        fn saved_light(&self, _pos: Position) -> Result<u8, ()> {
            Ok(self.light)
        }
        fn set_block(&mut self, pos: Position, id: u8) -> Result<bool, ()> {
            let old = self.blocks.entry(pos).or_insert(0);
            if *old == id {
                return Ok(false);
            }
            *old = id;
            Ok(true)
        }
    }

    #[test]
    fn opaque_table_matches_native_uu_o() {
        for id in [1_u8, 18, 35, 49, 87, 95] {
            assert!(is_opaque(id), "{id}");
        }
        for id in [0_u8, 6, 39, 40, 51, 79] {
            assert!(!is_opaque(id), "{id}");
        }
    }

    #[test]
    fn noop_gate_draws_once() {
        let mut world = MockWorld::default();
        let mut rng = JavaRandom::new(7);
        let outcome = tick(&mut world, (0, 64, 0), 39, &mut rng).unwrap();
        assert_eq!(outcome.events.len(), 1);
    }

    #[test]
    fn valid_spread_places_mushroom_with_dead_recompute_draws() {
        let mut world = MockWorld::default();
        world.blocks.insert((0, 64, 0), 39);
        world.blocks.insert((1, 63, 1), 1);
        let mut rng = JavaRandom::new(18);
        let outcome = tick(&mut world, (0, 64, 0), 39, &mut rng).unwrap();
        assert_eq!(world.blocks.get(&(1, 64, 1)), Some(&39));
        // gate + 4 target draws + 2 dead draws, in that order.
        let bounds: Vec<i32> = outcome
            .events
            .iter()
            .filter_map(|event| match event {
                MushroomEvent::DrawInt { bound, .. } => Some(*bound),
                _ => None,
            })
            .collect();
        assert_eq!(bounds, vec![100, 3, 2, 2, 3, 3, 3]);
    }
}
