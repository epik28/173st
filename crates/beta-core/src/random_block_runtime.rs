//! Unified dispatch for the in-scope Beta 1.7.3 random block callbacks.
//!
//! The caller owns selection, chunk order, weather, eligibility, notifications,
//! drop generation and unavailable-chunk policy. Formulas live in their
//! accepted modules (`grass_tick`, `sapling_tick`, `leaf_decay`, `crop_growth`,
//! `farmland_tick`, `column_growth`, `fire_block`, `mushroom_tick`); this
//! module only routes IDs and keeps the shared world RNG intact. Unsupported
//! blocks are reported instead of being silently skipped, and no RNG is
//! consumed before a route is decided.
use crate::{
    column_growth, crop_growth, farmland_tick, fire_block, grass_tick, java_random::JavaRandom,
    leaf_decay, mushroom_tick, sapling_tick,
};

pub type Position = (i32, i32, i32);

/// `uu.n[id]` is true for exactly these 32 native block IDs.
pub const NATIVE_RANDOM_TICKABLE_IDS: [u8; 32] = [
    2, 6, 8, 10, 11, 18, 28, 31, 32, 37, 38, 39, 40, 50, 51, 59, 60, 70, 72, 74, 75, 76, 77, 78,
    79, 80, 81, 83, 86, 91, 92, 95,
];

#[must_use]
pub fn is_native_random_tickable(id: u8) -> bool {
    NATIVE_RANDOM_TICKABLE_IDS.contains(&id)
}

/// Where one native random-tick ID is executed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Grass,
    Sapling,
    /// Fluids are transitioned by the accepted FLUIDS runtime, not here.
    Fluid(u8),
    Leaves,
    Mushroom,
    Fire,
    Crops,
    Farmland,
    Cactus,
    Reed,
    Unsupported(u8),
}

/// The in-scope routing table. Every callback ID of TICKS-001 has an explicit
/// route; IDs outside the random-tickable set are `Unsupported`.
#[must_use]
pub const fn route(id: u8) -> Route {
    match id {
        2 => Route::Grass,
        6 => Route::Sapling,
        8..=11 => Route::Fluid(id),
        18 => Route::Leaves,
        39 | 40 => Route::Mushroom,
        51 => Route::Fire,
        59 => Route::Crops,
        60 => Route::Farmland,
        81 => Route::Cactus,
        83 => Route::Reed,
        _ => Route::Unsupported(id),
    }
}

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
    /// Native `fd.a` flag (remote worlds skip local sapling growth).
    fn remote(&self) -> bool;
    fn light_above(&self, pos: Position) -> Result<u8, Self::Error>;
    /// Native `fd.a(III)` availability over the full ±radius box.
    fn neighborhood_loaded(&self, pos: Position, radius: i32) -> Result<bool, Self::Error>;
    /// Run the caller's tree generator requested by a sapling.
    fn generate_tree(&mut self, pos: Position) -> Result<(), Self::Error>;
    /// Remove a leaf that failed its support search, producing native drops.
    fn remove_leaves(&mut self, pos: Position) -> Result<(), Self::Error>;
    fn crop_environment(&self, pos: Position) -> Result<crop_growth::CropEnvironment, Self::Error>;
    fn crop_age(&self, pos: Position) -> Result<u8, Self::Error>;
    /// Native crop removal (set air and produce the seed/wheat drops).
    fn remove_crop(&mut self, pos: Position) -> Result<(), Self::Error>;
    fn set_age(&mut self, pos: Position, age: u8) -> Result<(), Self::Error>;
    /// Native `fd.d` air predicate; defaults to the block read.
    fn block_is_air(&self, pos: Position) -> Result<bool, Self::Error> {
        Ok(self.block(pos.0, pos.1, pos.2)? == 0)
    }
    /// Native `fd.b` set block-and-metadata; defaults to set then metadata.
    fn set_block_and_metadata(
        &mut self,
        pos: Position,
        id: u8,
        metadata: u8,
    ) -> Result<bool, Self::Error> {
        let accepted = self.set_block(pos, id)?;
        if accepted {
            self.set_metadata(pos, metadata)?;
        }
        Ok(accepted)
    }
    /// Native `fd.h` normal-cube predicate for the fire support checks.
    fn block_is_normal_cube(&self, pos: Position) -> Result<bool, Self::Error>;
    /// Native `fd.C` raining flag for the fire rain branches.
    fn fire_is_raining(&self) -> Result<bool, Self::Error>;
    /// Native `fd.t` can-lightning-strike-at predicate for fire.
    fn fire_can_lightning_strike_at(&self, pos: Position) -> Result<bool, Self::Error>;
    /// Native `fd.c` scheduling for the fire reschedule (delay 40).
    fn fire_schedule(&mut self, pos: Position, id: u8, delay: i32) -> Result<(), Self::Error>;
    /// Native TNT priming (`uu.an.c(fd,x,y,z,1)`) after a fire spread hit.
    fn prime_tnt(&mut self, pos: Position) -> Result<(), Self::Error>;
    /// Native `fd.m` saved light for the mushroom growth check.
    fn mushroom_saved_light(&self, pos: Position) -> Result<u8, Self::Error>;
}

/// Adapts a dispatch world to the accepted fire-block world surface.
struct FireDispatch<'a, W: RandomBlockWorld>(pub &'a mut W);

impl<W: RandomBlockWorld> fire_block::FireWorld for FireDispatch<'_, W> {
    type Error = W::Error;
    fn block_id(&self, pos: Position) -> Result<u8, Self::Error> {
        self.0.block(pos.0, pos.1, pos.2)
    }
    fn metadata(&self, pos: Position) -> Result<u8, Self::Error> {
        self.0.metadata(pos)
    }
    fn set_metadata(&mut self, pos: Position, metadata: u8) -> Result<bool, Self::Error> {
        // The dispatch world's setter reports unit success; the fire surface
        // mirrors the native boolean acceptance of fd.e(int,int,int,int).
        self.0.set_metadata(pos, metadata)?;
        Ok(true)
    }
    fn set_block(&mut self, pos: Position, id: u8) -> Result<bool, Self::Error> {
        self.0.set_block(pos, id)
    }
    fn set_block_and_metadata(
        &mut self,
        pos: Position,
        id: u8,
        metadata: u8,
    ) -> Result<bool, Self::Error> {
        self.0.set_block_and_metadata(pos, id, metadata)
    }
    fn schedule(&mut self, pos: Position, id: u8, delay: i32) -> Result<(), Self::Error> {
        self.0.fire_schedule(pos, id, delay)
    }
    fn is_air(&self, pos: Position) -> Result<bool, Self::Error> {
        self.0.block_is_air(pos)
    }
    fn is_normal_cube(&self, pos: Position) -> Result<bool, Self::Error> {
        self.0.block_is_normal_cube(pos)
    }
    fn is_raining(&self) -> Result<bool, Self::Error> {
        self.0.fire_is_raining()
    }
    fn can_lightning_strike_at(&self, pos: Position) -> Result<bool, Self::Error> {
        self.0.fire_can_lightning_strike_at(pos)
    }
    fn prime_tnt(&mut self, pos: Position) -> Result<(), Self::Error> {
        self.0.prime_tnt(pos)
    }
}

/// Adapts a dispatch world to the accepted mushroom world surface.
struct MushroomDispatch<'a, W: RandomBlockWorld>(pub &'a mut W);

impl<W: RandomBlockWorld> mushroom_tick::MushroomWorld for MushroomDispatch<'_, W> {
    type Error = W::Error;
    fn block_id(&self, pos: Position) -> Result<u8, Self::Error> {
        self.0.block(pos.0, pos.1, pos.2)
    }
    fn is_air(&self, pos: Position) -> Result<bool, Self::Error> {
        self.0.block_is_air(pos)
    }
    fn saved_light(&self, pos: Position) -> Result<u8, Self::Error> {
        self.0.mushroom_saved_light(pos)
    }
    fn set_block(&mut self, pos: Position, id: u8) -> Result<bool, Self::Error> {
        self.0.set_block(pos, id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dispatch {
    Handled,
    /// The block is a fluid; the caller must run the accepted FLUIDS runtime.
    Fluid(u8),
    /// Neighbourhood data was unavailable, so the leaf model refused to decide.
    IncompleteNeighborhood,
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
    match route(block) {
        Route::Grass => {
            if let Some(edit) = grass_tick::tick(world, pos, rng)? {
                world.set_block(edit.position, edit.block)?;
            }
        }
        Route::Sapling => {
            let outcome = sapling_tick::random_tick(
                world.remote(),
                world.metadata(pos)?,
                world.light_above(pos)?,
                rng,
            );
            match outcome {
                sapling_tick::SaplingTick::Unchanged => {}
                sapling_tick::SaplingTick::SetMetadata(metadata) => {
                    world.set_metadata(pos, metadata)?;
                }
                sapling_tick::SaplingTick::GenerateTree => world.generate_tree(pos)?,
            }
        }
        Route::Fluid(id) => return Ok(Dispatch::Fluid(id)),
        Route::Leaves => {
            let metadata = world.metadata(pos)?;
            let box_loaded = world.neighborhood_loaded(pos, 5)?;
            let mut failure = None;
            let outcome = leaf_decay::random_tick(metadata, box_loaded, |dx, dy, dz| {
                match world.block(pos.0 + dx, pos.1 + dy, pos.2 + dz) {
                    Ok(id) => Some(id),
                    Err(error) => {
                        failure = Some(error);
                        None
                    }
                }
            });
            if let Some(error) = failure {
                return Err(error);
            }
            match outcome {
                leaf_decay::LeafTick::Unchanged => {}
                leaf_decay::LeafTick::ClearCheckBit(metadata) => {
                    world.set_metadata(pos, metadata)?;
                }
                leaf_decay::LeafTick::Decay => world.remove_leaves(pos)?,
                leaf_decay::LeafTick::IncompleteNeighborhood => {
                    return Ok(Dispatch::IncompleteNeighborhood);
                }
            }
        }
        Route::Mushroom => {
            mushroom_tick::tick(&mut MushroomDispatch(world), pos, block, rng)?;
        }
        Route::Fire => {
            fire_block::tick(&mut FireDispatch(world), pos, rng)?;
        }
        Route::Crops => {
            let environment = world.crop_environment(pos)?;
            let age = world.crop_age(pos)?;
            if !crop_growth::survives(&environment) {
                world.remove_crop(pos)?;
            } else {
                let grown = crop_growth::random_tick_age(&environment, age, rng);
                if grown != age {
                    world.set_age(pos, grown)?;
                }
            }
        }
        Route::Farmland => match farmland_tick::tick(world.farmland_environment(pos)?, rng) {
            farmland_tick::FarmlandChange::Unchanged => {}
            farmland_tick::FarmlandChange::Moisture(value) => world.set_metadata(pos, value)?,
            farmland_tick::FarmlandChange::Dirt => {
                world.set_block(pos, 3)?;
            }
        },
        Route::Cactus | Route::Reed => {
            let above = (pos.0, pos.1.wrapping_add(1), pos.2);
            // Native checks air before reading height or metadata.
            if world.block(above.0, above.1, above.2)? == 0 {
                let height = world.column_height(pos, block)?;
                if height < 3 {
                    match column_growth::random_tick(world.metadata(pos)?, height, true) {
                        column_growth::ColumnGrowth::Unchanged => {}
                        column_growth::ColumnGrowth::Age(value) => {
                            world.set_metadata(pos, value)?;
                        }
                        column_growth::ColumnGrowth::PlaceAboveAndResetAge => {
                            world.set_block(above, block)?;
                            world.set_metadata(pos, 0)?;
                        }
                    }
                }
            }
        }
        Route::Unsupported(id) => return Ok(Dispatch::Unsupported(id)),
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
        trees: usize,
        scheduled: Vec<(Position, u8, i32)>,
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
            if id == 0 { 0 } else { 255 }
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
        fn remote(&self) -> bool {
            false
        }
        fn light_above(&self, _: Position) -> Result<u8, ()> {
            Ok(9)
        }
        fn neighborhood_loaded(&self, _: Position, _: i32) -> Result<bool, ()> {
            Ok(true)
        }
        fn generate_tree(&mut self, _: Position) -> Result<(), ()> {
            self.trees += 1;
            Ok(())
        }
        fn remove_leaves(&mut self, _: Position) -> Result<(), ()> {
            Ok(())
        }
        fn crop_environment(&self, _: Position) -> Result<crop_growth::CropEnvironment, ()> {
            Ok(crop_growth::CropEnvironment {
                soil: [Some(1); 9],
                neighbors: [false; 9],
                light_at_crop: 9,
                sees_sky: true,
                light_above: 9,
            })
        }
        fn crop_age(&self, _: Position) -> Result<u8, ()> {
            Ok(0)
        }
        fn remove_crop(&mut self, _: Position) -> Result<(), ()> {
            Ok(())
        }
        fn set_age(&mut self, _: Position, _: u8) -> Result<(), ()> {
            Ok(())
        }
        fn block_is_normal_cube(&self, pos: Position) -> Result<bool, ()> {
            Ok(matches!(
                self.blocks.get(&pos).copied().unwrap_or(0),
                1 | 2 | 3 | 4 | 5 | 17 | 35 | 87
            ))
        }
        fn fire_is_raining(&self) -> Result<bool, ()> {
            Ok(false)
        }
        fn fire_can_lightning_strike_at(&self, _: Position) -> Result<bool, ()> {
            Ok(false)
        }
        fn fire_schedule(&mut self, pos: Position, id: u8, delay: i32) -> Result<(), ()> {
            self.scheduled.push((pos, id, delay));
            Ok(())
        }
        fn prime_tnt(&mut self, _: Position) -> Result<(), ()> {
            Ok(())
        }
        fn mushroom_saved_light(&self, _: Position) -> Result<u8, ()> {
            Ok(0)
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

    #[test]
    fn fluids_are_routed_without_touching_rng() {
        let mut world = World::default();
        for id in [8, 9, 10, 11] {
            world.blocks.insert((0, 10, 0), id);
            let mut rng = JavaRandom::new(4);
            let before = rng;
            assert_eq!(
                tick_selected(&mut world, (0, 10, 0), &mut rng),
                Ok(Dispatch::Fluid(id))
            );
            assert_eq!(rng, before);
        }
    }

    #[test]
    fn fire_and_mushrooms_are_handled_by_the_accepted_modules() {
        let mut world = World::default();
        world.blocks.insert((0, 10, 0), 51);
        world.blocks.insert((0, 9, 0), 1);
        let mut rng = JavaRandom::new(4);
        assert_eq!(
            tick_selected(&mut world, (0, 10, 0), &mut rng),
            Ok(Dispatch::Handled)
        );
        assert_eq!(world.scheduled, vec![((0, 10, 0), 51, 40)]);

        let mut world = World::default();
        world.blocks.insert((0, 10, 0), 39);
        world.blocks.insert((1, 9, 1), 1);
        let mut rng = JavaRandom::new(18);
        assert_eq!(
            tick_selected(&mut world, (0, 10, 0), &mut rng),
            Ok(Dispatch::Handled)
        );
        assert_eq!(world.blocks.get(&(1, 10, 1)), Some(&39));
    }

    #[test]
    fn in_scope_routes_cover_the_card_table() {
        for id in [2, 6, 18, 39, 40, 51, 59, 60, 81, 83] {
            assert!(!matches!(route(id), Route::Unsupported(_)), "{id}");
            assert!(is_native_random_tickable(id), "{id}");
        }
        for id in 8..=11 {
            assert_eq!(route(id), Route::Fluid(id));
        }
        assert_eq!(route(7), Route::Unsupported(7));
    }

    #[test]
    fn sapling_metadata_and_tree_paths_are_wired() {
        let mut world = World::default();
        world.blocks.insert((0, 10, 0), 6);
        // nextInt(30) == 0 for this seed, metadata bit 8 already set.
        let mut rng = JavaRandom::new(seed_with_first_bound_30_zero());
        world.metadata = 8;
        assert_eq!(
            tick_selected(&mut world, (0, 10, 0), &mut rng),
            Ok(Dispatch::Handled)
        );
        assert_eq!(world.trees, 1);

        let mut world = World::default();
        world.blocks.insert((0, 10, 0), 6);
        let mut rng = JavaRandom::new(seed_with_first_bound_30_zero());
        assert_eq!(
            tick_selected(&mut world, (0, 10, 0), &mut rng),
            Ok(Dispatch::Handled)
        );
        assert_eq!(world.metadata, 8);
        assert_eq!(world.trees, 0);
    }

    fn seed_with_first_bound_30_zero() -> i64 {
        (0..1000)
            .find(|seed| JavaRandom::new(*seed).next_int_bound(30) == Ok(0))
            .expect("a seed exists")
    }
}
