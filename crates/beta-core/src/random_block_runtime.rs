//! Opt-in dispatch for independently verified random block callbacks.
//!
//! The caller owns selection, chunk order, weather, eligibility, notifications,
//! drop generation, and unavailable-chunk policy. Unsupported blocks are
//! reported rather than silently skipped. This is not a complete world tick.
use crate::{column_growth, farmland_tick, grass_tick, java_random::JavaRandom};

pub type Position = (i32, i32, i32);

pub trait RandomBlockWorld: grass_tick::GrassWorld {
    fn farmland_environment(
        &self,
        pos: Position,
    ) -> Result<farmland_tick::FarmlandEnvironment, Self::Error>;
    /// Contiguous same-type blocks from the selected block downwards.
    fn column_height(&self, pos: Position, block: u8) -> Result<usize, Self::Error>;
    fn metadata(&self, pos: Position) -> Result<u8, Self::Error>;
    fn set_metadata(&mut self, pos: Position, metadata: u8) -> Result<(), Self::Error>;
    /// Apply native block change including required neighbor notifications.
    /// A successful call returns whether native placement accepted the change.
    fn set_block(&mut self, pos: Position, block: u8) -> Result<bool, Self::Error>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dispatch {
    Handled,
    Unsupported(u8),
}

/// Execute one selected callback with the shared world RNG. On a world error,
/// both RNG and the world may already have changed; caller owns recovery.
pub fn tick_selected<W: RandomBlockWorld>(
    world: &mut W,
    pos: Position,
    rng: &mut JavaRandom,
) -> Result<Dispatch, W::Error> {
    let block = world.block(pos.0, pos.1, pos.2)?;
    match block {
        2 => {
            if let Some(edit) = grass_tick::tick(world, pos, rng)? {
                world.set_block(edit.position, edit.block)?;
            }
        }
        60 => match farmland_tick::tick(world.farmland_environment(pos)?, rng) {
            farmland_tick::FarmlandChange::Unchanged => {}
            farmland_tick::FarmlandChange::Moisture(value) => world.set_metadata(pos, value)?,
            farmland_tick::FarmlandChange::Dirt => {
                world.set_block(pos, 3)?;
            }
        },
        81 | 83 => {
            let above = (pos.0, pos.1.wrapping_add(1), pos.2);
            // Native checks air before reading height or metadata.
            if world.block(above.0, above.1, above.2)? == 0 {
                let height = world.column_height(pos, block)?;
                if height < 3 {
                    match column_growth::random_tick(world.metadata(pos)?, height, true) {
                        column_growth::ColumnGrowth::Unchanged => {}
                        column_growth::ColumnGrowth::Age(value) => {
                            world.set_metadata(pos, value)?
                        }
                        column_growth::ColumnGrowth::PlaceAboveAndResetAge => {
                            world.set_block(above, block)?;
                            world.set_metadata(pos, 0)?;
                        }
                    }
                }
            }
        }
        _ => return Ok(Dispatch::Unsupported(block)),
    }
    Ok(Dispatch::Handled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    #[derive(Default)]
    struct World {
        blocks: HashMap<Position, u8>,
        metadata: u8,
        changes: Vec<(Position, u8)>,
    }
    impl grass_tick::GrassWorld for World {
        type Error = ();
        fn block(&self, x: i32, y: i32, z: i32) -> Result<u8, ()> {
            Ok(*self.blocks.get(&(x, y, z)).unwrap_or(&0))
        }
        fn light(&self, _: i32, _: i32, _: i32) -> Result<u8, ()> {
            Ok(15)
        }
        fn opacity(&self, id: u8) -> u8 {
            if id == 0 {
                0
            } else {
                255
            }
        }
    }
    impl RandomBlockWorld for World {
        fn farmland_environment(
            &self,
            _: Position,
        ) -> Result<farmland_tick::FarmlandEnvironment, ()> {
            Ok(farmland_tick::FarmlandEnvironment {
                moisture: self.metadata,
                water_nearby: false,
                rain_above: false,
                wheat_above: false,
            })
        }
        fn column_height(&self, _: Position, _: u8) -> Result<usize, ()> {
            Ok(2)
        }
        fn metadata(&self, _: Position) -> Result<u8, ()> {
            Ok(self.metadata)
        }
        fn set_metadata(&mut self, _: Position, value: u8) -> Result<(), ()> {
            self.metadata = value;
            Ok(())
        }
        fn set_block(&mut self, pos: Position, id: u8) -> Result<bool, ()> {
            self.blocks.insert(pos, id);
            self.changes.push((pos, id));
            Ok(true)
        }
    }
    #[test]
    fn native_sequential_callbacks_share_rng() {
        let mut count = 0;
        for row in include_str!("../../../tests/fixtures/random_block_runtime/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<i32> = row.split('\t').map(|v| v.parse().unwrap()).collect();
            let mut calc = JavaRandom::new(f[0] as i64);
            let target = (
                calc.next_int_bound(3).unwrap() - 1,
                10 + calc.next_int_bound(5).unwrap() - 3,
                calc.next_int_bound(3).unwrap() - 1,
            );
            let mut g = World::default();
            g.blocks.insert((0, 10, 0), 2);
            g.blocks.insert((0, 11, 0), 0);
            g.blocks.entry(target).or_insert(3);
            g.blocks
                .entry((target.0, target.1 + 1, target.2))
                .or_insert(0);
            let mut farm = World::default();
            farm.blocks.insert((0, 10, 0), 60);
            farm.metadata = 2;
            let mut cane = World::default();
            cane.blocks.insert((0, 10, 0), 83);
            cane.metadata = 15;
            let mut rng = JavaRandom::new(f[0] as i64);
            for world in [&mut g, &mut farm, &mut cane] {
                assert_eq!(
                    tick_selected(world, (0, 10, 0), &mut rng),
                    Ok(Dispatch::Handled)
                );
            }
            let grass = g.changes.first().copied().unwrap_or(((0, 0, 0), 0));
            assert_eq!(
                (grass.1 as i32, (grass.0).0, (grass.0).1, (grass.0).2),
                (f[1], f[2], f[3], f[4]),
                "{row}"
            );
            assert_eq!(
                (
                    farm.metadata as i32,
                    *farm.blocks.get(&(0, 10, 0)).unwrap() as i32,
                    cane.metadata as i32,
                    *cane.blocks.get(&(0, 11, 0)).unwrap_or(&0) as i32,
                    rng.next_int()
                ),
                (f[5], f[6], f[7], f[8], f[9]),
                "{row}"
            );
            count += 1;
        }
        assert_eq!(count, 128);
    }
    #[test]
    fn unsupported_block_does_not_consume_rng() {
        let mut world = World::default();
        let mut rng = JavaRandom::new(1);
        let before = rng;
        assert_eq!(
            tick_selected(&mut world, (0, 0, 0), &mut rng),
            Ok(Dispatch::Unsupported(0))
        );
        assert_eq!(rng, before);
    }
}
