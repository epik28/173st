//! Dispenser (`xq`, id 23) with its `az` tile, translated from the
//! pinned client bytecode (REDSTONE-001-A02).
//!
//! Native shape kept one-to-one: `xq.b` rising-edge neighbour gate
//! (`fd.s(self) || fd.s(above)`, changed block must provide power),
//! `xq.e()` delay 4, `xq.a(fd,...Random)` update re-check,
//! `az.b()` reservoir-style slot selection with `a(slot, 1)` taking
//! one item, spawn records only (`sl` arrow 262, `vv` egg 344,
//! `by` snowball 332, otherwise `hl` item), and `fd.e` blockfx codes
//! 1002 (projectile) / 1000 (item) / 2000 (direction) / 1001 (empty,
//! no RNG consumed). Projectile flight itself is out of scope: only
//! the spawn record is emitted, matching the frozen protocol.

use super::{
    DISPENSER_ID, ItemStackCore, PlayEventPlayer, RedstoneResult, RedstoneRuntime, RedstoneWorld,
    SpawnRecord, TilePayload,
};

/// `xq.e()` scheduled delay.
pub const DISPENSER_DELAY: i32 = 4;
/// Arrow item id (`gm.j`).
pub const ARROW_ITEM_ID: i32 = 262;
/// Egg item id (`gm.aN`).
pub const EGG_ITEM_ID: i32 = 344;
/// Snowball item id (`gm.aB`).
pub const SNOWBALL_ITEM_ID: i32 = 332;

impl<W: RedstoneWorld> RedstoneRuntime<W> {
    /// `xq.b(fd, x, y, z, changedId)` neighbour change: schedule one
    /// `e()`-delayed tick when the changed block can provide power
    /// (`uu.f()`) and the dispenser or the cell above it is powered
    /// through `fd.s`.
    pub fn dispenser_neighbor(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        changed_id: u8,
    ) -> RedstoneResult<(), W::Error> {
        if changed_id > 0
            && self.can_provide(changed_id)
            && (self.any_access_power(x, y, z)?
                || self.any_access_power(x, y.wrapping_add(1), z)?)
        {
            self.schedule(x, y, z, DISPENSER_ID, DISPENSER_DELAY)?;
        }
        Ok(())
    }

    /// `xq.a(fd, x, y, z, Random)` scheduled `updateTick`: fire only
    /// while still powered (`fd.s(self) || fd.s(above)`).
    pub fn dispenser_update_tick(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
    ) -> RedstoneResult<(), W::Error> {
        if self.any_access_power(x, y, z)? || self.any_access_power(x, y.wrapping_add(1), z)? {
            self.dispenser_fire(x, y, z)?;
        }
        Ok(())
    }

    /// `xq.a(fd, x, y, z, gs)` activation: opens the dispenser GUI in
    /// the client (no protocol event) and reports handled. `B` (the
    /// generation flag) is always false in this bounded runtime.
    pub fn dispenser_activate(
        &mut self,
        _x: i32,
        _y: i32,
        _z: i32,
    ) -> RedstoneResult<bool, W::Error> {
        Ok(true)
    }

    /// `xq.c(fd, x, y, z)` onAdded: `rw.c` installs a fresh empty
    /// `az` tile, then `xq.h` orients the dispenser from the opaque
    /// neighbours (`uu.o`, mirrored by the trait's normal-cube test
    /// for the frozen block set) and writes the facing meta.
    pub fn dispenser_on_added(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        self.record_tileset(x, y, z, "az", TilePayload::Az([None; 9]));
        self.world.set_dispenser_items(x, y, z, [None; 9])?;
        self.dispenser_orient(x, y, z)?;
        Ok(())
    }

    fn dispenser_orient(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        let west = self.normal_at(x.wrapping_sub(1), y, z)?;
        let east = self.normal_at(x.wrapping_add(1), y, z)?;
        let below = self.normal_at(x, y.wrapping_sub(1), z)?;
        let above = self.normal_at(x, y.wrapping_add(1), z)?;
        let mut dir = 3;
        if west && !east {
            dir = 3;
        }
        if east && !west {
            dir = 2;
        }
        if below && !above {
            dir = 5;
        }
        if above && !below {
            dir = 4;
        }
        self.set_meta_notify(x, y, z, dir as u8)?;
        Ok(())
    }

    /// `az.b()`: reservoir selection over the non-empty slots
    /// (`nextInt(1)`, `nextInt(2)`, ... in slot order), then
    /// `az.a(slot, 1)` takes a single item (slot empties at count 1).
    /// Returns the taken stack (count 1 when the slot held more).
    fn dispenser_take(&mut self, items: &mut [Option<ItemStackCore>; 9]) -> Option<ItemStackCore> {
        let mut chosen: Option<usize> = None;
        let mut bound: i32 = 1;
        for (slot, entry) in items.iter().enumerate() {
            if entry.is_some() {
                let draw = self.rng_next_int_bound(bound);
                bound += 1;
                if draw == 0 {
                    chosen = Some(slot);
                }
            }
        }
        let slot = chosen?;
        let stack = items[slot]?;
        if stack.count <= 1 {
            items[slot] = None;
            Some(stack)
        } else {
            items[slot] = Some(ItemStackCore {
                count: stack.count - 1,
                ..stack
            });
            Some(ItemStackCore { count: 1, ..stack })
        }
    }

    fn dispenser_spawn(
        &mut self,
        class_name: &str,
        position: (f64, f64, f64),
        item: Option<ItemStackCore>,
    ) -> RedstoneResult<(), W::Error> {
        let record = SpawnRecord {
            class_name: class_name.to_string(),
            position,
            item,
        };
        self.events.push(super::RedstoneEvent::Spawn {
            record: record.clone(),
        });
        self.world.record_spawn(&record)?;
        Ok(())
    }

    /// `fd.e(id, x, y, z, param)` blockfx: the tracked world records
    /// `blockfx`, then the `fd.a(null, ...)` playevent it delegates to.
    fn dispenser_block_fx(
        &mut self,
        id: i32,
        x: i32,
        y: i32,
        z: i32,
        param: i32,
    ) -> RedstoneResult<(), W::Error> {
        self.events
            .push(super::RedstoneEvent::BlockFx { id, x, y, z, param });
        self.play_event(PlayEventPlayer::Null, id, x, y, z, param);
        Ok(())
    }

    /// `java.util.Random.nextGaussian()` over the tracked world
    /// random, including the cached spare value (reset by `set_seed`).
    fn rng_next_gaussian(&mut self) -> f64 {
        if let Some(spare) = self.gaussian_spare.take() {
            return spare;
        }
        loop {
            let v1 = 2.0 * self.rng_next_double() - 1.0;
            let v2 = 2.0 * self.rng_next_double() - 1.0;
            let s = v1 * v1 + v2 * v2;
            if s < 1.0 && s != 0.0 {
                let multiplier = (-2.0 * s.ln() / s).sqrt();
                self.gaussian_spare = Some(v2 * multiplier);
                return v1 * multiplier;
            }
        }
    }

    /// `xq.c(fd, x, y, z, Random)` firing routine.
    fn dispenser_fire(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        let meta = self.meta_at(x, y, z)?;
        let (dx, dz): (i32, i32) = match meta {
            3 => (0, 1),
            2 => (0, -1),
            5 => (1, 0),
            _ => (-1, 0),
        };
        let mut items = self.world.dispenser_items(x, y, z)?;
        let selected = self.dispenser_take(&mut items);
        self.world.set_dispenser_items(x, y, z, items)?;
        let px = f64::from(x) + f64::from(dx) * 0.6 + 0.5;
        let py = f64::from(y) + 0.5;
        let pz = f64::from(z) + f64::from(dz) * 0.6 + 0.5;
        let Some(stack) = selected else {
            // Empty tile: blockfx 1001 only, no RNG, no direction fx.
            self.dispenser_block_fx(1001, x, y, z, 0)?;
            return Ok(());
        };
        match stack.id {
            ARROW_ITEM_ID => {
                self.dispenser_spawn("sl", (px, py, pz), None)?;
                self.dispenser_block_fx(1002, x, y, z, 0)?;
            }
            EGG_ITEM_ID => {
                self.dispenser_spawn("vv", (px, py, pz), None)?;
                self.dispenser_block_fx(1002, x, y, z, 0)?;
            }
            SNOWBALL_ITEM_ID => {
                self.dispenser_spawn("by", (px, py, pz), None)?;
                self.dispenser_block_fx(1002, x, y, z, 0)?;
            }
            _ => {
                // `hl` item entity: motion draws come from the world
                // random before the spawn; only the record is kept.
                let speed = self.rng_next_double() * 0.1 + 0.2;
                let _motion_x = f64::from(dx) * speed
                    + self.rng_next_gaussian() * 0.007_499_999_832_361_937 * 6.0;
                let _motion_y = 0.20000000298023224
                    + self.rng_next_gaussian() * 0.007_499_999_832_361_937 * 6.0;
                let _motion_z = f64::from(dz) * speed
                    + self.rng_next_gaussian() * 0.007_499_999_832_361_937 * 6.0;
                self.dispenser_spawn("hl", (px, py - 0.3, pz), Some(stack))?;
                self.dispenser_block_fx(1000, x, y, z, 0)?;
            }
        }
        self.dispenser_block_fx(2000, x, y, z, (dx + 1) + (dz + 1) * 3)?;
        Ok(())
    }

    /// `xq.b(fd, x, y, z)` onRemoved: spill the tile contents as item
    /// entities (10..30 per draw, `nextInt(21)+10` capped at the stack)
    /// and remove the tile (`rw.b`). Native draws here come from the
    /// dispenser's own untracked `Random`, so no frozen case pins
    /// them; this runtime draws from its single tracked random and
    /// records the draws, which keeps item conservation observable.
    pub fn dispenser_on_removed(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        let mut items = self.world.dispenser_items(x, y, z)?;
        for entry in &mut items {
            let Some(mut stack) = *entry else {
                continue;
            };
            let ox = self.rng_next_float() * 0.8 + 0.1;
            let oy = self.rng_next_float() * 0.8 + 0.1;
            let oz = self.rng_next_float() * 0.8 + 0.1;
            let position = (
                f64::from((x as f32) + ox),
                f64::from((y as f32) + oy),
                f64::from((z as f32) + oz),
            );
            while stack.count > 0 {
                let mut amount = self.rng_next_int_bound(21) + 10;
                if amount > stack.count {
                    amount = stack.count;
                }
                stack.count -= amount;
                let _motion_x = self.rng_next_gaussian() * 0.05;
                let _motion_y = self.rng_next_gaussian() * 0.05 + 0.2;
                let _motion_z = self.rng_next_gaussian() * 0.05;
                self.dispenser_spawn(
                    "hl",
                    position,
                    Some(ItemStackCore {
                        count: amount,
                        ..stack
                    }),
                )?;
            }
            *entry = None;
        }
        self.world.set_dispenser_items(x, y, z, [None; 9])?;
        self.record_removetile(x, y, z, "az");
        Ok(())
    }
}
