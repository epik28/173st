//! Piston (`jq`, ids 33/29), moving block (`h`, 34) and piston head
//! (`ut`, 36) with its `uk` tile, translated from the pinned client
//! bytecode (REDSTONE-001-A02).
//!
//! Native shape kept one-to-one: `jq.h` neighbour power gate, `jq.f`
//! power test, static `jq.a(id, fd, x, y, z, flag)` pushability,
//! static `jq.h(fd, x, y, z, dir)` chain scan (limit 12), `jq.i`
//! extend scan+move, `jq.a(fd, x, y, z, type, dir)` block events
//! (0 = extend, 1 = retract), `uk.l()` tile finish, `ut.b` head
//! removal and `h.b` moving-block removal. The `jq.b` busy flag is
//! tracked per piston instance (33 normal / 29 sticky).

use super::{
    Cell, MOVING_PISTON_ID, OBSIDIAN_ID, PISTON_HEAD_ID, PISTON_ID, PistonTile, RedstoneError,
    RedstoneResult, RedstoneRuntime, RedstoneWorld, STICKY_PISTON_ID, TilePayload,
};

/// Maximum number of blocks a piston pushes/pulls (`jq.h`/`jq.i` stop at
/// the 13th block: the loop runs while `count < 13` and refuses when
/// `count == 12` meets another pushable non-liquid block).
pub const PISTON_MAX_PUSHED: i32 = 12;

/// Direction offsets `wj.b/c/d` indexed by `dir` (0 down, 1 up, 2 north,
/// 3 south, 4 west, 5 east).
pub const DIRECTION_OFFSETS: [Cell; 6] = [
    (0, -1, 0),
    (0, 1, 0),
    (0, 0, -1),
    (0, 0, 1),
    (-1, 0, 0),
    (1, 0, 0),
];

/// `jq.d(meta)`: facing direction bits.
#[must_use]
pub const fn piston_dir(meta: u8) -> i32 {
    (meta & 7) as i32
}

/// `jq.e(meta)`: extended bit.
#[must_use]
pub const fn piston_extended(meta: u8) -> bool {
    meta & 8 != 0
}

/// `uu.h()` = material `ln.j()` mobility for a block id, from the pinned
/// JAR (reflection-probed): 2 = piston-family/portal materials
/// (`ln.B`/`ln.y`), 1 = the liquid-like materials (`ln.g/h/i/j/m/o/r/t/v/x/z/A`
/// and the `sg`/`aq` subclasses), 0 = everything else.
#[must_use]
pub const fn block_material_mobility(id: u8) -> i32 {
    match id {
        29 | 33 | 34 | 36 | 90 => 2,
        6 | 8 | 9 | 10 | 11 | 18 | 26 | 30 | 31 | 32 | 37 | 38 | 39 | 40 | 50 | 51 | 55 | 59
        | 64 | 65 | 69 | 70 | 71 | 72 | 75 | 76 | 77 | 78 | 81 | 83 | 86 | 91 | 92 | 93 | 94 => 1,
        _ => 0,
    }
}

/// `uu.m() == -1.0f` (`bo` hardness): bedrock (7), piston head (36,
/// `ut` ctor `c(-1.0f)`) and portal (90).
#[must_use]
pub const fn block_hardness_is_unbreakable(id: u8) -> bool {
    matches!(id, 7 | 36 | 90)
}

/// Block ids whose normal placement creates a tile entity via `rw.c`
/// (`fd.b(x,y,z) != null` in `jq.a`): dispenser 23 (`xq`/`az`), note
/// block 25, mob spawner 52, chest 54, furnace 61/62, sign 63/68,
/// jukebox 84. The piston head (36, also `rw`) is refused earlier by
/// its `-1.0f` hardness. `uk` tiles themselves are detected through
/// the world trait.
#[must_use]
pub const fn block_has_tile_entity(id: u8) -> bool {
    matches!(id, 23 | 25 | 36 | 52 | 54 | 61 | 62 | 63 | 68 | 84)
}

/// `uk.a()` interpolated progress at a partial tick.
#[must_use]
pub fn uk_progress_at(tile: &PistonTile, partial: f32) -> f32 {
    let p = if partial > 1.0 { 1.0 } else { partial };
    tile.progress + (tile.progress_prev - tile.progress) * p
}

/// `uk.b/c/d(float)` displacement along one axis at a partial tick.
#[must_use]
pub fn uk_offset(tile: &PistonTile, partial: f32, axis: usize) -> f32 {
    let directed = if tile.extending {
        uk_progress_at(tile, partial) - 1.0
    } else {
        1.0 - uk_progress_at(tile, partial)
    };
    let Some(offset) = DIRECTION_OFFSETS.get((tile.dir & 7) as usize) else {
        return 0.0;
    };
    let component = [offset.0, offset.1, offset.2]
        .get(axis)
        .copied()
        .unwrap_or(0);
    directed * component as f32
}

impl<W: RedstoneWorld> RedstoneRuntime<W> {
    fn offset_of(dir: i32) -> RedstoneResult<Cell, W::Error> {
        DIRECTION_OFFSETS
            .get(dir as usize)
            .copied()
            .ok_or(RedstoneError::Invalid("piston direction outside 0..5"))
    }

    fn piston_busy(&self, piston_id: u8) -> bool {
        if piston_id == STICKY_PISTON_ID {
            self.piston_busy_sticky
        } else {
            self.piston_busy_normal
        }
    }

    fn set_piston_busy(&mut self, piston_id: u8, value: bool) {
        if piston_id == STICKY_PISTON_ID {
            self.piston_busy_sticky = value;
        } else {
            self.piston_busy_normal = value;
        }
    }

    /// `jq.b(fd, x, y, z, changedId)` neighbour change: skip while this
    /// piston instance is handling a block event (`jq.b` field).
    pub fn piston_neighbor(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        let id = self.id_at(x, y, z)?;
        if self.piston_busy(id) {
            return Ok(());
        }
        self.piston_h(x, y, z)
    }

    /// `jq.c(fd, x, y, z)` onAdded: evaluate power unless a tile
    /// entity already sits at the cell.
    pub fn piston_on_added(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        if self.world.piston_tile(x, y, z)?.is_none() {
            self.piston_h(x, y, z)?;
        }
        Ok(())
    }

    /// `jq.h(fd, x, y, z)`: the power gate. Raw-writes the extended bit
    /// and fires blockEvent 0 (extend) / 1 (retract) toward `dir`.
    fn piston_h(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<(), W::Error> {
        let meta = self.meta_at(x, y, z)?;
        let dir = piston_dir(meta);
        let powered = self.piston_is_powered(x, y, z, dir)?;
        if meta == 7 {
            return Ok(());
        }
        if powered && !piston_extended(meta) {
            if self.piston_can_push_chain(x, y, z, dir)? {
                self.set_meta_raw(x, y, z, (dir | 8) as u8)?;
                self.block_event(x, y, z, 0, dir)?;
            }
        } else if !powered && piston_extended(meta) {
            self.set_meta_raw(x, y, z, dir as u8)?;
            self.block_event(x, y, z, 1, dir)?;
        }
        Ok(())
    }

    /// `jq.f(fd, x, y, z, dir)`: powered test, byte-for-byte, including
    /// the excluded facing direction and the six trailing unconditional
    /// probes (`self` side 0, two above side 1, the four horizontal
    /// neighbours of the cell above side 2/3/4/5).
    fn piston_is_powered(
        &self,
        x: i32,
        y: i32,
        z: i32,
        dir: i32,
    ) -> RedstoneResult<bool, W::Error> {
        if dir != 0 && self.powering_access(x, y.wrapping_sub(1), z, 0)? {
            return Ok(true);
        }
        if dir != 1 && self.powering_access(x, y.wrapping_add(1), z, 1)? {
            return Ok(true);
        }
        if dir != 2 && self.powering_access(x, y, z.wrapping_sub(1), 2)? {
            return Ok(true);
        }
        if dir != 3 && self.powering_access(x, y, z.wrapping_add(1), 3)? {
            return Ok(true);
        }
        if dir != 5 && self.powering_access(x.wrapping_add(1), y, z, 5)? {
            return Ok(true);
        }
        if dir != 4 && self.powering_access(x.wrapping_sub(1), y, z, 4)? {
            return Ok(true);
        }
        if self.powering_access(x, y, z, 0)? {
            return Ok(true);
        }
        if self.powering_access(x, y.wrapping_add(2), z, 1)? {
            return Ok(true);
        }
        if self.powering_access(x, y.wrapping_add(1), z.wrapping_sub(1), 2)? {
            return Ok(true);
        }
        if self.powering_access(x, y.wrapping_add(1), z.wrapping_add(1), 3)? {
            return Ok(true);
        }
        if self.powering_access(x.wrapping_sub(1), y.wrapping_add(1), z, 4)? {
            return Ok(true);
        }
        if self.powering_access(x.wrapping_add(1), y.wrapping_add(1), z, 5)? {
            return Ok(true);
        }
        Ok(false)
    }

    /// Static `jq.a(id, fd, x, y, z, flag)`: can this block be moved?
    /// Obsidian (49) never; an extended piston never; an unextended
    /// piston is judged by the tile check alone; otherwise hardness
    /// `-1.0f` and material mobility 2 refuse, mobility 1 refuses only
    /// when `flag` is false (the sticky-pull candidate test), and a
    /// tile entity at the cell refuses.
    fn piston_block_can_be_moved(
        &self,
        id: u8,
        x: i32,
        y: i32,
        z: i32,
        allow_mobility_one: bool,
    ) -> RedstoneResult<bool, W::Error> {
        if id == 0 {
            return Ok(false);
        }
        if id == OBSIDIAN_ID {
            return Ok(false);
        }
        if id == PISTON_ID || id == STICKY_PISTON_ID {
            if piston_extended(self.meta_at(x, y, z)?) {
                return Ok(false);
            }
        } else {
            if block_hardness_is_unbreakable(id) {
                return Ok(false);
            }
            let mobility = block_material_mobility(id);
            if mobility == 2 {
                return Ok(false);
            }
            if !allow_mobility_one && mobility == 1 {
                return Ok(false);
            }
        }
        if self.world.piston_tile(x, y, z)?.is_some() {
            return Ok(false);
        }
        if block_has_tile_entity(id) {
            return Ok(false);
        }
        Ok(true)
    }

    /// Static `jq.h(fd, x, y, z, dir)`: walk the push chain. Returns
    /// false at the 13th pushable block (`count == 12`) or on any
    /// immovable block; air or a mobility-1 block ends the chain as
    /// success without being counted.
    fn piston_can_push_chain(
        &self,
        x: i32,
        y: i32,
        z: i32,
        dir: i32,
    ) -> RedstoneResult<bool, W::Error> {
        let offset = Self::offset_of(dir)?;
        let (mut cx, mut cy, mut cz) = (
            x.wrapping_add(offset.0),
            y.wrapping_add(offset.1),
            z.wrapping_add(offset.2),
        );
        let mut count: i32 = 0;
        while count < 13 {
            if cy <= 0 || cy >= 127 {
                return Ok(false);
            }
            let id = self.id_at(cx, cy, cz)?;
            if id == 0 {
                return Ok(true);
            }
            if !self.piston_block_can_be_moved(id, cx, cy, cz, true)? {
                return Ok(false);
            }
            if block_material_mobility(id) == 1 {
                return Ok(true);
            }
            if count == PISTON_MAX_PUSHED {
                return Ok(false);
            }
            cx = cx.wrapping_add(offset.0);
            cy = cy.wrapping_add(offset.1);
            cz = cz.wrapping_add(offset.2);
            count += 1;
        }
        Ok(true)
    }

    /// `jq.i(fd, x, y, z, dir)`: extend scan, then rewrite the chain
    /// backwards as `36` heads carrying `uk` tiles. The destination
    /// cell writes use untracked `fd.a(IIIII)` (no setblock event, no
    /// neighbour notify, but `lm.a` onRemoved/onAdded still run).
    fn piston_extend_i(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        dir: i32,
        piston_id: u8,
        sticky: bool,
    ) -> RedstoneResult<bool, W::Error> {
        let offset = Self::offset_of(dir)?;
        let (mut cx, mut cy, mut cz) = (
            x.wrapping_add(offset.0),
            y.wrapping_add(offset.1),
            z.wrapping_add(offset.2),
        );
        let mut count: i32 = 0;
        while count < 13 {
            if cy <= 0 || cy >= 127 {
                return Ok(false);
            }
            let id = self.id_at(cx, cy, cz)?;
            if id == 0 {
                break;
            }
            if !self.piston_block_can_be_moved(id, cx, cy, cz, true)? {
                return Ok(false);
            }
            if block_material_mobility(id) == 1 {
                break;
            }
            if count == PISTON_MAX_PUSHED {
                return Ok(false);
            }
            cx = cx.wrapping_add(offset.0);
            cy = cy.wrapping_add(offset.1);
            cz = cz.wrapping_add(offset.2);
            count += 1;
        }
        loop {
            if (cx, cy, cz) == (x, y, z) {
                return Ok(true);
            }
            let (bx, by, bz) = (
                cx.wrapping_sub(offset.0),
                cy.wrapping_sub(offset.1),
                cz.wrapping_sub(offset.2),
            );
            let id2 = self.id_at(bx, by, bz)?;
            let meta2 = self.meta_at(bx, by, bz)?;
            if id2 == piston_id && (bx, by, bz) == (x, y, z) {
                let head_meta = (dir | if sticky { 8 } else { 0 }) as u8;
                self.piston_set_block_lm(cx, cy, cz, PISTON_HEAD_ID, head_meta)?;
                let tile = PistonTile::new(MOVING_PISTON_ID, head_meta, dir as u8, true, false);
                self.piston_set_tile(cx, cy, cz, tile)?;
            } else {
                self.piston_set_block_lm(cx, cy, cz, PISTON_HEAD_ID, meta2)?;
                let tile = PistonTile::new(id2, meta2, dir as u8, true, false);
                self.piston_set_tile(cx, cy, cz, tile)?;
            }
            cx = bx;
            cy = by;
            cz = bz;
        }
    }

    /// Untracked `fd.a(IIIII)` -> `lm.a` block write: no `setblock`
    /// event and no neighbour notification, but the old block's
    /// onRemoved and the new block's onAdded still run.
    fn piston_set_block_lm(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        id: u8,
        meta: u8,
    ) -> RedstoneResult<bool, W::Error> {
        if meta > 15 {
            return Err(RedstoneError::Invalid("meta outside nibble range"));
        }
        let old_id = self.id_at(x, y, z)?;
        let old_meta = self.meta_at(x, y, z)?;
        if old_id == id && old_meta == meta {
            return Ok(false);
        }
        self.world.write_id(x, y, z, id)?;
        if old_id != 0 {
            self.on_removed(old_id, x, y, z)?;
        }
        self.world.write_meta_raw(x, y, z, meta)?;
        if id != 0 {
            self.on_added(id, x, y, z)?;
        }
        Ok(true)
    }

    /// `fd.a(x, y, z, uk)` tile set: tileset event, then world storage.
    fn piston_set_tile(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        tile: PistonTile,
    ) -> RedstoneResult<(), W::Error> {
        self.record_tileset(x, y, z, "uk", TilePayload::Uk(tile));
        self.world.set_piston_tile(x, y, z, Some(tile))?;
        Ok(())
    }

    /// `fd.p(x, y, z)` tile removal: the recorded class is the tile
    /// currently stored (`uk` here, otherwise `none`).
    fn piston_remove_tile(&mut self, x: i32, y: i32, z: i32) -> RedstoneResult<String, W::Error> {
        let class = if self.world.piston_tile(x, y, z)?.is_some() {
            "uk"
        } else {
            "none"
        };
        self.record_removetile(x, y, z, class);
        self.world.set_piston_tile(x, y, z, None)?;
        Ok(class.to_string())
    }

    /// `uk.l()`: finish instantly. When progress `l < 1`, snaps both
    /// progress fields to 1, removes the tile (`fd.p`), invalidates it
    /// (`ow.i`, unobservable), and restores the carried block when the
    /// cell still holds a piston head (36) via tracked `fd.b`.
    fn piston_tile_l(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        tile: PistonTile,
    ) -> RedstoneResult<(), W::Error> {
        if tile.progress >= 1.0 {
            return Ok(());
        }
        self.piston_remove_tile(x, y, z)?;
        if self.id_at(x, y, z)? == PISTON_HEAD_ID {
            self.set_block(x, y, z, tile.block_id, tile.block_meta)?;
        }
        Ok(())
    }

    /// `jq.a(fd, x, y, z, type, dir)` block-event dispatch (the
    /// surrounding `block_event` already recorded the event).
    pub fn piston_block_event(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        event_type: i32,
        dir: i32,
    ) -> RedstoneResult<(), W::Error> {
        let piston_id = self.id_at(x, y, z)?;
        self.set_piston_busy(piston_id, true);
        let result = match event_type {
            0 => self.piston_extend_event(x, y, z, dir, piston_id),
            1 => self.piston_retract_event(x, y, z, dir, piston_id),
            _ => Ok(()),
        };
        self.set_piston_busy(piston_id, false);
        result
    }

    fn piston_extend_event(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        dir: i32,
        piston_id: u8,
    ) -> RedstoneResult<(), W::Error> {
        let sticky = piston_id == STICKY_PISTON_ID;
        if self.piston_extend_i(x, y, z, dir, piston_id, sticky)? {
            self.set_meta_notify(x, y, z, (dir | 8) as u8)?;
            let pitch = self.rng_next_float() * 0.25 + 0.6;
            self.sound(
                f64::from(x) + 0.5,
                f64::from(y) + 0.5,
                f64::from(z) + 0.5,
                "tile.piston.out",
                0.5,
                pitch,
            )?;
        }
        Ok(())
    }

    fn piston_retract_event(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        dir: i32,
        piston_id: u8,
    ) -> RedstoneResult<(), W::Error> {
        let offset = Self::offset_of(dir)?;
        let sticky = piston_id == STICKY_PISTON_ID;
        let head = (
            x.wrapping_add(offset.0),
            y.wrapping_add(offset.1),
            z.wrapping_add(offset.2),
        );
        if let Some(tile) = self.world.piston_tile(head.0, head.1, head.2)? {
            self.piston_tile_l(head.0, head.1, head.2, tile)?;
        }
        self.piston_set_block_lm(x, y, z, PISTON_HEAD_ID, dir as u8)?;
        self.piston_set_tile(
            x,
            y,
            z,
            PistonTile::new(piston_id, dir as u8, dir as u8, false, true),
        )?;
        // Native reuses the x/y/z locals: a successful sticky pull
        // rebinds them to the head cell before the sound below.
        let (mut sx, mut sy, mut sz) = (x, y, z);
        if sticky {
            let cell2 = (
                x.wrapping_add(offset.0 * 2),
                y.wrapping_add(offset.1 * 2),
                z.wrapping_add(offset.2 * 2),
            );
            let mut id12 = self.id_at(cell2.0, cell2.1, cell2.2)?;
            let mut meta13 = self.meta_at(cell2.0, cell2.1, cell2.2)?;
            let mut pulled = false;
            if id12 == PISTON_HEAD_ID
                && let Some(tile) = self.world.piston_tile(cell2.0, cell2.1, cell2.2)?
                && i32::from(tile.dir) == dir
                && tile.extending
            {
                self.piston_tile_l(cell2.0, cell2.1, cell2.2, tile)?;
                id12 = tile.block_id;
                meta13 = tile.block_meta;
                pulled = true;
            }
            let can_pull = !pulled
                && id12 > 0
                && self.piston_block_can_be_moved(id12, cell2.0, cell2.1, cell2.2, false)?
                && (block_material_mobility(id12) == 0
                    || id12 == PISTON_ID
                    || id12 == STICKY_PISTON_ID);
            if can_pull {
                self.set_piston_busy(piston_id, false);
                let cleared = self.set_block_fd_f(cell2.0, cell2.1, cell2.2, 0);
                self.set_piston_busy(piston_id, true);
                cleared?;
                sx = head.0;
                sy = head.1;
                sz = head.2;
                self.piston_set_block_lm(head.0, head.1, head.2, PISTON_HEAD_ID, meta13)?;
                self.piston_set_tile(
                    head.0,
                    head.1,
                    head.2,
                    PistonTile::new(id12, meta13, dir as u8, false, false),
                )?;
            } else if !pulled {
                self.set_piston_busy(piston_id, false);
                let cleared = self.set_block_fd_f(head.0, head.1, head.2, 0);
                self.set_piston_busy(piston_id, true);
                cleared?;
            }
        } else {
            self.set_piston_busy(piston_id, false);
            let cleared = self.set_block_fd_f(head.0, head.1, head.2, 0);
            self.set_piston_busy(piston_id, true);
            cleared?;
        }
        let pitch = self.rng_next_float() * 0.15 + 0.6;
        self.sound(
            f64::from(sx) + 0.5,
            f64::from(sy) + 0.5,
            f64::from(sz) + 0.5,
            "tile.piston.in",
            0.5,
            pitch,
        )?;
        Ok(())
    }

    /// `h.b(fd, x, y, z, changedId)` moving-block neighbour change:
    /// orphaned moving blocks clear themselves; backed by a piston,
    /// the change is forwarded to that piston.
    pub fn moving_block_neighbor(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        _changed_id: u8,
    ) -> RedstoneResult<(), W::Error> {
        let meta = self.meta_at(x, y, z)?;
        let offset = Self::offset_of(piston_dir(meta))?;
        let behind = (
            x.wrapping_sub(offset.0),
            y.wrapping_sub(offset.1),
            z.wrapping_sub(offset.2),
        );
        let behind_id = self.id_at(behind.0, behind.1, behind.2)?;
        if behind_id != PISTON_ID && behind_id != STICKY_PISTON_ID {
            self.set_block_fd_f(x, y, z, 0)?;
        } else {
            self.piston_neighbor(behind.0, behind.1, behind.2)?;
        }
        Ok(())
    }

    /// `h.b(fd, x, y, z)` moving-block onRemoved: when the piston
    /// behind is still extended, drop it and clear it.
    pub fn moving_block_on_removed(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
    ) -> RedstoneResult<(), W::Error> {
        let meta = self.meta_at(x, y, z)?;
        let dir = piston_dir(meta);
        let offset = Self::offset_of(dir)?;
        let behind = (
            x.wrapping_sub(offset.0),
            y.wrapping_sub(offset.1),
            z.wrapping_sub(offset.2),
        );
        let behind_id = self.id_at(behind.0, behind.1, behind.2)?;
        if behind_id == PISTON_ID || behind_id == STICKY_PISTON_ID {
            let behind_meta = self.meta_at(behind.0, behind.1, behind.2)?;
            if piston_extended(behind_meta) {
                self.drop_block(behind.0, behind.1, behind.2, behind_meta, behind_id)?;
                self.set_block_fd_f(behind.0, behind.1, behind.2, 0)?;
            }
        }
        Ok(())
    }

    /// `ut.b(fd, x, y, z)` piston-head onRemoved: finish the `uk`
    /// tile when present, otherwise `rw.b` (unobservable `uu.b` plus
    /// the `fd.p` tile removal).
    pub fn piston_head_on_removed(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
    ) -> RedstoneResult<(), W::Error> {
        if let Some(tile) = self.world.piston_tile(x, y, z)? {
            self.piston_tile_l(x, y, z, tile)?;
        } else {
            self.piston_remove_tile(x, y, z)?;
        }
        Ok(())
    }

    /// `ut.a(fd, x, y, z, gs)` head activation: with no tile, remove
    /// the head and report handled.
    pub fn piston_head_activate(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
    ) -> RedstoneResult<bool, W::Error> {
        if self.world.piston_tile(x, y, z)?.is_none() {
            self.set_block_fd_f(x, y, z, 0)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }
}
