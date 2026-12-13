//! Native fire-block tick (`yq.a`) and animate tick (`yq.b`) of Beta 1.7.3.
//!
//! `tick` mirrors the bytecode of `yq.a(fd,int,int,int,Random)` exactly: the
//! netherrack shortcut, the support check, the rain branch, metadata ageing,
//! rescheduling with delay 40, the burnout check, the six directional spread
//! attempts and the 3x6x3 neighbourhood loop (including the native quirk that
//! one rain query uses the centre `z` instead of the loop `z`). `animate`
//! mirrors `yq.b(fd,int,int,int,Random)` sound and smoke emission.
//!
//! Every world query, RNG draw and edit is returned as an ordered
//! [`FireEvent`], so parity probes can compare the full interaction trace with
//! the native oracle. An unsupported world query is an error from the supplied
//! [`FireWorld`], never silently treated as air by this module.

use crate::java_random::JavaRandom;

pub type Position = (i32, i32, i32);

pub const FIRE_ID: u8 = 51;
pub const NETHERRACK_ID: u8 = 87;
pub const TNT_ID: u8 = 46;
/// Native `yq.e()` reschedule delay.
pub const SCHEDULE_DELAY: i32 = 40;

/// First registered flammability value (`yq.a[]`, set by `yq.k()`).
#[must_use]
pub const fn flammability(id: u8) -> i32 {
    match id {
        5 | 17 | 53 | 85 => 5,
        18 | 35 => 30,
        31 => 60,
        46 => 15,
        47 => 30,
        _ => 0,
    }
}

/// Second registered value (`yq.b[]`): the `nextInt(bound) < burnability`
/// threshold of the six directional spread attempts.
#[must_use]
pub const fn burnability(id: u8) -> i32 {
    match id {
        5 | 53 | 85 => 20,
        17 => 5,
        18 | 35 => 60,
        31 => 100,
        46 => 100,
        47 => 20,
        _ => 0,
    }
}

/// World surface used by the native fire tick. Mirrors the intercepted `fd`
/// methods of the bounded oracle: block/metadata reads and writes, air and
/// normal-cube predicates, rain queries, scheduling and TNT priming.
pub trait FireWorld {
    type Error;
    fn block_id(&self, pos: Position) -> Result<u8, Self::Error>;
    /// Metadata nibble at a position (native `fd.e(int,int,int)`).
    fn metadata(&self, pos: Position) -> Result<u8, Self::Error>;
    fn set_metadata(&mut self, pos: Position, metadata: u8) -> Result<bool, Self::Error>;
    fn set_block(&mut self, pos: Position, id: u8) -> Result<bool, Self::Error>;
    fn set_block_and_metadata(
        &mut self,
        pos: Position,
        id: u8,
        metadata: u8,
    ) -> Result<bool, Self::Error>;
    /// Native `fd.c(x,y,z,id,delay)` scheduling.
    fn schedule(&mut self, pos: Position, id: u8, delay: i32) -> Result<(), Self::Error>;
    fn is_air(&self, pos: Position) -> Result<bool, Self::Error>;
    /// Native `fd.h(int,int,int)` (material solid and opaque cube predicate).
    fn is_normal_cube(&self, pos: Position) -> Result<bool, Self::Error>;
    /// Native `fd.C()` is-raining flag.
    fn is_raining(&self) -> Result<bool, Self::Error>;
    /// Native `fd.t(int,int,int)` can-lightning-strike-at predicate.
    fn can_lightning_strike_at(&self, pos: Position) -> Result<bool, Self::Error>;
    /// Native `uu.an.c(fd,x,y,z,1)` TNT priming after a successful spread hit.
    fn prime_tnt(&mut self, pos: Position) -> Result<(), Self::Error>;
}

/// Extra world surface for the animate tick (`yq.b` sound and particles).
pub trait FireAnimateWorld: FireWorld {
    fn play_sound(
        &mut self,
        x: f64,
        y: f64,
        z: f64,
        name: &'static str,
        volume: f32,
        pitch: f32,
    ) -> Result<(), Self::Error>;
    // Mirrors the native fd.a(String,DDDDDD) particle signature.
    #[allow(clippy::too_many_arguments)]
    fn add_particle(
        &mut self,
        name: &'static str,
        x: f64,
        y: f64,
        z: f64,
        vx: f64,
        vy: f64,
        vz: f64,
    ) -> Result<(), Self::Error>;
}

/// One ordered interaction of the native tick/animate with world or RNG.
#[derive(Debug, Clone, PartialEq)]
pub enum FireEvent {
    Block {
        position: Position,
        id: u8,
    },
    Metadata {
        position: Position,
        metadata: u8,
    },
    SetMetadata {
        position: Position,
        metadata: u8,
        accepted: bool,
    },
    SetBlock {
        position: Position,
        id: u8,
        accepted: bool,
    },
    SetBlockAndMetadata {
        position: Position,
        id: u8,
        metadata: u8,
        accepted: bool,
    },
    Schedule {
        position: Position,
        id: u8,
        delay: i32,
    },
    IsAir {
        position: Position,
        air: bool,
    },
    IsNormalCube {
        position: Position,
        normal: bool,
    },
    IsRaining(bool),
    CanLightningStrikeAt {
        position: Position,
        strike: bool,
    },
    DrawInt {
        bound: i32,
        value: i32,
    },
    DrawFloat(f32),
    PrimeTnt {
        position: Position,
    },
    Sound {
        x: f64,
        y: f64,
        z: f64,
        name: &'static str,
        volume: f32,
        pitch: f32,
    },
    Particle {
        name: &'static str,
        x: f64,
        y: f64,
        z: f64,
        vx: f64,
        vy: f64,
        vz: f64,
    },
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FireOutcome {
    pub events: Vec<FireEvent>,
}

fn draw_int(rng: &mut JavaRandom, bound: i32, events: &mut Vec<FireEvent>) -> i32 {
    let value = rng
        .next_int_bound(bound)
        .expect("native fire draw bound is positive by construction");
    events.push(FireEvent::DrawInt { bound, value });
    value
}

fn draw_float(rng: &mut JavaRandom, events: &mut Vec<FireEvent>) -> f32 {
    let value = rng.next_float();
    events.push(FireEvent::DrawFloat(value));
    value
}

fn below(pos: Position) -> Position {
    (pos.0, pos.1.wrapping_sub(1), pos.2)
}

/// Neighbour offsets of the private native helpers `h`/`i`, in native order.
const NEIGHBOR_OFFSETS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, -1, 0),
    (0, 1, 0),
    (0, 0, -1),
    (0, 0, 1),
];

fn shifted(pos: Position, offset: (i32, i32, i32)) -> Position {
    (
        pos.0.wrapping_add(offset.0),
        pos.1.wrapping_add(offset.1),
        pos.2.wrapping_add(offset.2),
    )
}

fn block<W: FireWorld>(
    world: &W,
    pos: Position,
    events: &mut Vec<FireEvent>,
) -> Result<u8, W::Error> {
    let id = world.block_id(pos)?;
    events.push(FireEvent::Block { position: pos, id });
    Ok(id)
}

fn is_normal_cube<W: FireWorld>(
    world: &W,
    pos: Position,
    events: &mut Vec<FireEvent>,
) -> Result<bool, W::Error> {
    let normal = world.is_normal_cube(pos)?;
    events.push(FireEvent::IsNormalCube {
        position: pos,
        normal,
    });
    Ok(normal)
}

fn is_raining<W: FireWorld>(world: &W, events: &mut Vec<FireEvent>) -> Result<bool, W::Error> {
    let raining = world.is_raining()?;
    events.push(FireEvent::IsRaining(raining));
    Ok(raining)
}

fn can_strike<W: FireWorld>(
    world: &W,
    pos: Position,
    events: &mut Vec<FireEvent>,
) -> Result<bool, W::Error> {
    let strike = world.can_lightning_strike_at(pos)?;
    events.push(FireEvent::CanLightningStrikeAt {
        position: pos,
        strike,
    });
    Ok(strike)
}

fn set_block<W: FireWorld>(
    world: &mut W,
    pos: Position,
    id: u8,
    events: &mut Vec<FireEvent>,
) -> Result<bool, W::Error> {
    let accepted = world.set_block(pos, id)?;
    events.push(FireEvent::SetBlock {
        position: pos,
        id,
        accepted,
    });
    Ok(accepted)
}

fn set_block_and_metadata<W: FireWorld>(
    world: &mut W,
    pos: Position,
    id: u8,
    metadata: u8,
    events: &mut Vec<FireEvent>,
) -> Result<bool, W::Error> {
    let accepted = world.set_block_and_metadata(pos, id, metadata)?;
    events.push(FireEvent::SetBlockAndMetadata {
        position: pos,
        id,
        metadata,
        accepted,
    });
    Ok(accepted)
}

/// Native private `h(fd,x,y,z)`: any of the six neighbours is flammable
/// (`yq.a[block] > 0`), queried in native order with short-circuiting.
fn neighbor_flammable<W: FireWorld>(
    world: &W,
    pos: Position,
    events: &mut Vec<FireEvent>,
) -> Result<bool, W::Error> {
    for offset in NEIGHBOR_OFFSETS {
        let id = block(world, shifted(pos, offset), events)?;
        if flammability(id) > 0 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Native private `c(xp,x,y,z)`: the block at the position is flammable.
fn flammable_at<W: FireWorld>(
    world: &W,
    pos: Position,
    events: &mut Vec<FireEvent>,
) -> Result<bool, W::Error> {
    Ok(flammability(block(world, pos, events)?) > 0)
}

/// Native public `a(fd,x,y,z)` support predicate.
fn has_support<W: FireWorld>(
    world: &W,
    pos: Position,
    events: &mut Vec<FireEvent>,
) -> Result<bool, W::Error> {
    if is_normal_cube(world, below(pos), events)? {
        return Ok(true);
    }
    neighbor_flammable(world, pos, events)
}

/// Native private `i(fd,x,y,z)`: maximum flammability among the neighbours of
/// an air cell, or 0 for a non-air cell.
fn spread_chance_at<W: FireWorld>(
    world: &W,
    pos: Position,
    events: &mut Vec<FireEvent>,
) -> Result<i32, W::Error> {
    let air = world.is_air(pos)?;
    events.push(FireEvent::IsAir { position: pos, air });
    if !air {
        return Ok(0);
    }
    let mut chance = 0_i32;
    for offset in NEIGHBOR_OFFSETS {
        let id = block(world, shifted(pos, offset), events)?;
        let value = flammability(id);
        if value > chance {
            chance = value;
        }
    }
    Ok(chance)
}

/// Native private `a(fd,x,y,z,bound,Random,meta)` directional spread attempt.
fn try_spread<W: FireWorld>(
    world: &mut W,
    target: Position,
    bound: i32,
    rng: &mut JavaRandom,
    meta: i32,
    events: &mut Vec<FireEvent>,
) -> Result<(), W::Error> {
    let burn = burnability(block(world, target, events)?);
    if draw_int(rng, bound, events) < burn {
        let is_tnt = block(world, target, events)? == TNT_ID;
        if draw_int(rng, meta + 10, events) < 5 {
            if !can_strike(world, target, events)? {
                let grown = meta + draw_int(rng, 5, events) / 4;
                let grown = if grown > 15 { 15 } else { grown };
                set_block_and_metadata(world, target, FIRE_ID, grown as u8, events)?;
            } else {
                set_block(world, target, 0, events)?;
            }
        } else {
            set_block(world, target, 0, events)?;
        }
        if is_tnt {
            world.prime_tnt(target)?;
            events.push(FireEvent::PrimeTnt { position: target });
        }
    }
    Ok(())
}

/// The native random/scheduled fire tick `yq.a(fd,x,y,z,Random)`.
pub fn tick<W: FireWorld>(
    world: &mut W,
    pos: Position,
    rng: &mut JavaRandom,
) -> Result<FireOutcome, W::Error> {
    let mut events = Vec::new();
    let on_netherrack = block(world, below(pos), &mut events)? == NETHERRACK_ID;
    if !has_support(world, pos, &mut events)? {
        set_block(world, pos, 0, &mut events)?;
    }
    if !on_netherrack && is_raining(world, &mut events)? {
        // Native order: centre, west, east, north, south (no below check).
        let strike_checks = [
            pos,
            (pos.0.wrapping_sub(1), pos.1, pos.2),
            (pos.0.wrapping_add(1), pos.1, pos.2),
            (pos.0, pos.1, pos.2.wrapping_sub(1)),
            (pos.0, pos.1, pos.2.wrapping_add(1)),
        ];
        let mut struck = false;
        for check in strike_checks {
            if can_strike(world, check, &mut events)? {
                struck = true;
                break;
            }
        }
        if struck {
            set_block(world, pos, 0, &mut events)?;
            return Ok(FireOutcome { events });
        }
    }
    let metadata = i32::from(world.metadata(pos)?);
    events.push(FireEvent::Metadata {
        position: pos,
        metadata: metadata as u8,
    });
    if metadata < 15 {
        let grown = metadata + draw_int(rng, 3, &mut events) / 2;
        let accepted = world.set_metadata(pos, grown as u8)?;
        events.push(FireEvent::SetMetadata {
            position: pos,
            metadata: grown as u8,
            accepted,
        });
    }
    world.schedule(pos, FIRE_ID, SCHEDULE_DELAY)?;
    events.push(FireEvent::Schedule {
        position: pos,
        id: FIRE_ID,
        delay: SCHEDULE_DELAY,
    });
    if !on_netherrack {
        if !neighbor_flammable(world, pos, &mut events)? {
            if !is_normal_cube(world, below(pos), &mut events)? || metadata > 3 {
                set_block(world, pos, 0, &mut events)?;
            }
            return Ok(FireOutcome { events });
        }
        if !flammable_at(world, below(pos), &mut events)?
            && metadata == 15
            && draw_int(rng, 4, &mut events) == 0
        {
            set_block(world, pos, 0, &mut events)?;
            return Ok(FireOutcome { events });
        }
    }
    // Directional spread attempts, in native order.
    let attempts: [((i32, i32, i32), i32); 6] = [
        ((1, 0, 0), 300),
        ((-1, 0, 0), 300),
        ((0, -1, 0), 250),
        ((0, 1, 0), 250),
        ((0, 0, -1), 300),
        ((0, 0, 1), 300),
    ];
    for (offset, bound) in attempts {
        try_spread(
            world,
            shifted(pos, offset),
            bound,
            rng,
            metadata,
            &mut events,
        )?;
    }
    // Neighbourhood loop: x outer, z middle, y from y-1 to y+4 inclusive.
    for cx in pos.0.wrapping_sub(1)..=pos.0.wrapping_add(1) {
        for cz in pos.2.wrapping_sub(1)..=pos.2.wrapping_add(1) {
            for cy in pos.1.wrapping_sub(1)..=pos.1.wrapping_add(4) {
                if cx == pos.0 && cy == pos.1 && cz == pos.2 {
                    continue;
                }
                let mut probability = 100_i32;
                if cy > pos.1.wrapping_add(1) {
                    probability += (cy - pos.1 - 1) * 100;
                }
                let flammability = spread_chance_at(world, (cx, cy, cz), &mut events)?;
                if flammability <= 0 {
                    continue;
                }
                let chance = (flammability + 40) / (metadata + 30);
                if chance <= 0 {
                    continue;
                }
                if draw_int(rng, probability, &mut events) > chance {
                    continue;
                }
                if is_raining(world, &mut events)? && can_strike(world, (cx, cy, cz), &mut events)?
                {
                    continue;
                }
                // Native quirk: the west rain query uses the centre z.
                if can_strike(world, (cx.wrapping_sub(1), cy, pos.2), &mut events)? {
                    continue;
                }
                if can_strike(world, (cx.wrapping_add(1), cy, cz), &mut events)? {
                    continue;
                }
                if can_strike(world, (cx, cy, cz.wrapping_sub(1)), &mut events)? {
                    continue;
                }
                if can_strike(world, (cx, cy, cz.wrapping_add(1)), &mut events)? {
                    continue;
                }
                let mut grown = metadata + draw_int(rng, 5, &mut events) / 4;
                if grown > 15 {
                    grown = 15;
                }
                set_block_and_metadata(world, (cx, cy, cz), FIRE_ID, grown as u8, &mut events)?;
            }
        }
    }
    Ok(FireOutcome { events })
}

fn particle<W: FireAnimateWorld>(
    world: &mut W,
    x: f32,
    y: f32,
    z: f32,
    events: &mut Vec<FireEvent>,
) -> Result<(), W::Error> {
    let (x, y, z) = (f64::from(x), f64::from(y), f64::from(z));
    world.add_particle("largesmoke", x, y, z, 0.0, 0.0, 0.0)?;
    events.push(FireEvent::Particle {
        name: "largesmoke",
        x,
        y,
        z,
        vx: 0.0,
        vy: 0.0,
        vz: 0.0,
    });
    Ok(())
}

/// The native animate tick `yq.b(fd,x,y,z,Random)`.
pub fn animate<W: FireAnimateWorld>(
    world: &mut W,
    pos: Position,
    rng: &mut JavaRandom,
) -> Result<FireOutcome, W::Error> {
    let mut events = Vec::new();
    let (x, y, z) = pos;
    if draw_int(rng, 24, &mut events) == 0 {
        let volume = 1.0_f32 + draw_float(rng, &mut events);
        let pitch = draw_float(rng, &mut events) * 0.7_f32 + 0.3_f32;
        let (sx, sy, sz) = (
            f64::from(x as f32 + 0.5_f32),
            f64::from(y as f32 + 0.5_f32),
            f64::from(z as f32 + 0.5_f32),
        );
        world.play_sound(sx, sy, sz, "fire.fire", volume, pitch)?;
        events.push(FireEvent::Sound {
            x: sx,
            y: sy,
            z: sz,
            name: "fire.fire",
            volume,
            pitch,
        });
    }
    let supported = is_normal_cube(world, below(pos), &mut events)?
        || flammable_at(world, below(pos), &mut events)?;
    if supported {
        for _ in 0..3 {
            let px = x as f32 + draw_float(rng, &mut events);
            let py = y as f32 + draw_float(rng, &mut events) * 0.5_f32 + 0.5_f32;
            let pz = z as f32 + draw_float(rng, &mut events);
            particle(world, px, py, pz, &mut events)?;
        }
        return Ok(FireOutcome { events });
    }
    // The remaining branches are independent sequential checks in native code.
    if flammable_at(world, (x.wrapping_sub(1), y, z), &mut events)? {
        for _ in 0..2 {
            let px = x as f32 + draw_float(rng, &mut events) * 0.1_f32;
            let py = y as f32 + draw_float(rng, &mut events);
            let pz = z as f32 + draw_float(rng, &mut events);
            particle(world, px, py, pz, &mut events)?;
        }
    }
    if flammable_at(world, (x.wrapping_add(1), y, z), &mut events)? {
        for _ in 0..2 {
            let px = (x.wrapping_add(1)) as f32 - draw_float(rng, &mut events) * 0.1_f32;
            let py = y as f32 + draw_float(rng, &mut events);
            let pz = z as f32 + draw_float(rng, &mut events);
            particle(world, px, py, pz, &mut events)?;
        }
    }
    if flammable_at(world, (x, y, z.wrapping_sub(1)), &mut events)? {
        for _ in 0..2 {
            let px = x as f32 + draw_float(rng, &mut events);
            let py = y as f32 + draw_float(rng, &mut events);
            let pz = z as f32 + draw_float(rng, &mut events) * 0.1_f32;
            particle(world, px, py, pz, &mut events)?;
        }
    }
    if flammable_at(world, (x, y, z.wrapping_add(1)), &mut events)? {
        for _ in 0..2 {
            let px = x as f32 + draw_float(rng, &mut events);
            let py = y as f32 + draw_float(rng, &mut events);
            let pz = (z.wrapping_add(1)) as f32 - draw_float(rng, &mut events) * 0.1_f32;
            particle(world, px, py, pz, &mut events)?;
        }
    }
    if flammable_at(world, (x, y.wrapping_add(1), z), &mut events)? {
        for _ in 0..2 {
            let px = x as f32 + draw_float(rng, &mut events);
            let py = (y.wrapping_add(1)) as f32 - draw_float(rng, &mut events) * 0.1_f32;
            let pz = z as f32 + draw_float(rng, &mut events);
            particle(world, px, py, pz, &mut events)?;
        }
    }
    Ok(FireOutcome { events })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct MockWorld {
        blocks: HashMap<Position, (u8, u8)>,
        raining: bool,
        scheduled: Vec<(Position, u8, i32)>,
        primed_tnt: Vec<Position>,
    }

    impl MockWorld {
        fn put(&mut self, pos: Position, id: u8, meta: u8) {
            self.blocks.insert(pos, (id, meta));
        }
    }

    impl FireWorld for MockWorld {
        type Error = ();
        fn block_id(&self, pos: Position) -> Result<u8, ()> {
            Ok(self.blocks.get(&pos).map_or(0, |cell| cell.0))
        }
        fn metadata(&self, pos: Position) -> Result<u8, ()> {
            Ok(self.blocks.get(&pos).map_or(0, |cell| cell.1))
        }
        fn set_metadata(&mut self, pos: Position, meta: u8) -> Result<bool, ()> {
            let cell = self.blocks.entry(pos).or_insert((0, 0));
            cell.1 = meta;
            Ok(true)
        }
        fn set_block(&mut self, pos: Position, id: u8) -> Result<bool, ()> {
            let cell = self.blocks.entry(pos).or_insert((0, 0));
            if cell.0 == id {
                return Ok(false);
            }
            cell.0 = id;
            cell.1 = 0;
            Ok(true)
        }
        fn set_block_and_metadata(&mut self, pos: Position, id: u8, meta: u8) -> Result<bool, ()> {
            let cell = self.blocks.entry(pos).or_insert((0, 0));
            if cell.0 == id && cell.1 == meta {
                return Ok(false);
            }
            *cell = (id, meta);
            Ok(true)
        }
        fn schedule(&mut self, pos: Position, id: u8, delay: i32) -> Result<(), ()> {
            self.scheduled.push((pos, id, delay));
            Ok(())
        }
        fn is_air(&self, pos: Position) -> Result<bool, ()> {
            Ok(self.block_id(pos)? == 0)
        }
        fn is_normal_cube(&self, pos: Position) -> Result<bool, ()> {
            // Stone-like cells in these mocks only.
            Ok(matches!(self.block_id(pos)?, 1 | 5 | 17 | 35 | 87))
        }
        fn is_raining(&self) -> Result<bool, ()> {
            Ok(self.raining)
        }
        fn can_lightning_strike_at(&self, _pos: Position) -> Result<bool, ()> {
            Ok(false)
        }
        fn prime_tnt(&mut self, pos: Position) -> Result<(), ()> {
            self.primed_tnt.push(pos);
            Ok(())
        }
    }

    impl FireAnimateWorld for MockWorld {
        fn play_sound(
            &mut self,
            _x: f64,
            _y: f64,
            _z: f64,
            _name: &'static str,
            _volume: f32,
            _pitch: f32,
        ) -> Result<(), ()> {
            Ok(())
        }
        fn add_particle(
            &mut self,
            _name: &'static str,
            _x: f64,
            _y: f64,
            _z: f64,
            _vx: f64,
            _vy: f64,
            _vz: f64,
        ) -> Result<(), ()> {
            Ok(())
        }
    }

    #[test]
    fn flammability_tables_match_native_registration() {
        assert_eq!(flammability(5), 5);
        assert_eq!(flammability(18), 30);
        assert_eq!(flammability(31), 60);
        assert_eq!(flammability(46), 15);
        assert_eq!(flammability(1), 0);
        assert_eq!(burnability(17), 5);
        assert_eq!(burnability(18), 60);
        assert_eq!(burnability(31), 100);
        assert_eq!(burnability(0), 0);
    }

    #[test]
    fn meta15_on_stone_schedules_and_burns_out_without_draws() {
        let mut world = MockWorld::default();
        world.put((0, 64, 0), 51, 15);
        world.put((0, 63, 0), 1, 0);
        let mut rng = JavaRandom::new(102);
        let outcome = tick(&mut world, (0, 64, 0), &mut rng).unwrap();
        assert_eq!(world.scheduled, vec![((0, 64, 0), 51, 40)]);
        assert_eq!(world.block_id((0, 64, 0)).unwrap(), 0);
        assert!(
            outcome
                .events
                .iter()
                .all(|event| !matches!(event, FireEvent::DrawInt { .. }))
        );
    }

    #[test]
    fn netherrack_support_skips_the_rain_query() {
        let mut world = MockWorld {
            raining: true,
            ..MockWorld::default()
        };
        world.put((0, 64, 0), 51, 15);
        world.put((0, 63, 0), 87, 0);
        let mut rng = JavaRandom::new(112);
        let outcome = tick(&mut world, (0, 64, 0), &mut rng).unwrap();
        assert!(
            outcome
                .events
                .iter()
                .all(|event| !matches!(event, FireEvent::IsRaining(_)))
        );
        assert_eq!(world.block_id((0, 64, 0)).unwrap(), 51);
    }

    #[test]
    fn successful_tnt_spread_hit_primes_tnt() {
        let mut world = MockWorld::default();
        world.put((0, 64, 0), 51, 0);
        world.put((0, 63, 0), 1, 0);
        world.put((1, 64, 0), 46, 0);
        let primed_seed = (0..5000).find(|candidate| {
            let mut probe = JavaRandom::new(*candidate);
            // meta 0 ageing draw (nextInt(3)), then the +x spread draws.
            let _ = probe.next_int_bound(3).unwrap();
            probe.next_int_bound(300).unwrap() < 100 && probe.next_int_bound(10).unwrap() < 5
        });
        let Some(seed) = primed_seed else {
            return;
        };
        let mut rng = JavaRandom::new(seed);
        tick(&mut world, (0, 64, 0), &mut rng).unwrap();
        assert_eq!(world.primed_tnt, vec![(1, 64, 0)]);
    }
}
