//! Bounded native-evidenced models for DIMENSIONS-001-C01: portal frame
//! activation/destruction/contact, Overworld/Nether travel, boat and
//! minecart ticks on fixed synthetic scenes, and a multi-tick wrapper over
//! the existing weather tick.
//!
//! The world is a single-chunk `BTreeMap<(x,y,z),(id,metadata)>` grid.
//! Missing cells read as air, matching the synthetic one-chunk native
//! oracle. Invalid inputs are rejected before any write is published by
//! the portal/travel entry points; the transport ticks pre-validate the
//! fixed scenes they support. Weather is never reimplemented here.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

pub type Grid = BTreeMap<(i32, i32, i32), (u8, u8)>;
pub type Pos = (i32, i32, i32);

/// Native synthetic-world block coordinate bounds (`fd.a`/`fd.f` in the
/// C01 oracle world): x/z in [-32_000_000, 32_000_000), y in [0, 128).
pub const WORLD_MIN_XZ: i32 = -32_000_000;
pub const WORLD_MAX_XZ: i32 = 32_000_000;
pub const WORLD_HEIGHT: i32 = 128;

/// Error for rejected dimensions inputs. Returning an error never
/// publishes partial portal writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimensionsError {
    InvalidPosition,
    InvalidDimension,
    NonFiniteValue,
    CoordinateOverflow,
    Unsupported,
}

impl fmt::Display for DimensionsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::InvalidPosition => "position is outside the bounded world",
            Self::InvalidDimension => "dimension pair is not Overworld/Nether travel",
            Self::NonFiniteValue => "value is not finite",
            Self::CoordinateOverflow => "coordinate arithmetic overflowed",
            Self::Unsupported => "scene is outside the native-evidenced bounded scope",
        };
        f.write_str(text)
    }
}

impl Error for DimensionsError {}

pub type DimensionsResult<T> = Result<T, DimensionsError>;

pub(crate) fn in_world(pos: Pos) -> bool {
    pos.0 >= WORLD_MIN_XZ
        && pos.0 < WORLD_MAX_XZ
        && pos.2 >= WORLD_MIN_XZ
        && pos.2 < WORLD_MAX_XZ
        && pos.1 >= 0
        && pos.1 < WORLD_HEIGHT
}

/// Block id at a world position; out-of-world reads are air, as in the
/// native synthetic world.
pub(crate) fn block_id(grid: &Grid, pos: Pos) -> u8 {
    if !in_world(pos) {
        return 0;
    }
    grid.get(&pos).map_or(0, |cell| cell.0)
}

pub(crate) fn block_meta(grid: &Grid, pos: Pos) -> u8 {
    if !in_world(pos) {
        return 0;
    }
    grid.get(&pos).map_or(0, |cell| cell.1)
}

pub(crate) fn shifted(pos: Pos, dx: i32, dy: i32, dz: i32) -> DimensionsResult<Pos> {
    Ok((
        pos.0
            .checked_add(dx)
            .ok_or(DimensionsError::CoordinateOverflow)?,
        pos.1
            .checked_add(dy)
            .ok_or(DimensionsError::CoordinateOverflow)?,
        pos.2
            .checked_add(dz)
            .ok_or(DimensionsError::CoordinateOverflow)?,
    ))
}

/// Java `in.b(double)`: floor to an `i32` block coordinate.
pub(crate) fn floor_block(value: f64) -> DimensionsResult<i32> {
    if !value.is_finite() {
        return Err(DimensionsError::NonFiniteValue);
    }
    let floored = value.floor();
    if floored < f64::from(i32::MIN) || floored > f64::from(i32::MAX) {
        return Err(DimensionsError::CoordinateOverflow);
    }
    #[allow(clippy::cast_possible_truncation)]
    Ok(floored as i32)
}

// ---------------------------------------------------------------------------
// Portal: `ak` activation/destruction/contact and the `ye` flint ignite
// path through `yq.c` fire placement.
// ---------------------------------------------------------------------------

pub mod portal {
    use super::{
        DimensionsError, DimensionsResult, Grid, Pos, block_id, block_meta, in_world, shifted,
    };
    use crate::fire_block::flammability;
    use crate::java_random::JavaRandom;
    use std::collections::BTreeMap;

    pub const OBSIDIAN_ID: u8 = 49;
    pub const FIRE_ID: u8 = 51;
    pub const PORTAL_ID: u8 = 90;

    /// One recorder-visible world event, in native order.
    #[derive(Debug, Clone, PartialEq)]
    pub enum PortalEvent {
        Sound {
            x: f64,
            y: f64,
            z: f64,
            name: &'static str,
            volume: f32,
            pitch: f32,
        },
        Set {
            position: Pos,
            id: u8,
            suppress_neighbors: bool,
        },
        OnRemoved {
            position: Pos,
            id: u8,
        },
        OnAdded {
            position: Pos,
            id: u8,
        },
    }

    /// One attempted block write. Metadata is reset to 0 by the native
    /// synthetic `fd.f`, so it is always 0 here.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct PortalWrite {
        pub position: Pos,
        pub id: u8,
        pub metadata: u8,
    }

    #[derive(Debug, Clone, Default, PartialEq)]
    pub struct PortalOutcome {
        /// Set by `try_activate_portal`/`ignite_with_flint` paths.
        pub activated: bool,
        /// Set when a neighbour-change/remove call removed a portal cell.
        pub destroyed: bool,
        pub events: Vec<PortalEvent>,
        pub writes: Vec<PortalWrite>,
    }

    #[derive(Debug, Clone, Default, PartialEq)]
    pub struct IgniteOutcome {
        /// `ye.a` always returns true (and damages the flint stack).
        pub result: bool,
        pub placed_fire: bool,
        pub activated: bool,
        pub scheduled: bool,
        pub events: Vec<PortalEvent>,
        pub writes: Vec<PortalWrite>,
    }

    /// Bounded recorder mirroring the C01 synthetic world `fd.f` override:
    /// records `set`, then `onRemoved(old)` for a nonzero old block, then
    /// `onAdded(new)` for a nonzero new block. Re-setting the same nonzero
    /// id records the `set` but fires no callbacks. Out-of-world writes
    /// are ignored without an event.
    pub(crate) struct Recorder<'a> {
        pub grid: &'a mut Grid,
        pub events: Vec<PortalEvent>,
        pub writes: Vec<PortalWrite>,
        pub scheduled: Vec<Pos>,
        pub portal_activated: bool,
    }

    impl<'a> Recorder<'a> {
        pub(crate) fn new(grid: &'a mut Grid) -> Self {
            Self {
                grid,
                events: Vec::new(),
                writes: Vec::new(),
                scheduled: Vec::new(),
                portal_activated: false,
            }
        }

        fn block(&self, pos: Pos) -> u8 {
            block_id(self.grid, pos)
        }

        pub(crate) fn set_block(
            &mut self,
            pos: Pos,
            id: u8,
            suppress_neighbors: bool,
            trigger_fire: bool,
        ) -> DimensionsResult<bool> {
            if !in_world(pos) {
                return Ok(false);
            }
            self.events.push(PortalEvent::Set {
                position: pos,
                id,
                suppress_neighbors,
            });
            self.writes.push(PortalWrite {
                position: pos,
                id,
                metadata: 0,
            });
            let old = self.block(pos);
            if old == id && old != 0 {
                return Ok(false);
            }
            if id == 0 {
                self.grid.remove(&pos);
            } else {
                self.grid.insert(pos, (id, 0));
            }
            if old != 0 {
                self.events.push(PortalEvent::OnRemoved {
                    position: pos,
                    id: old,
                });
            }
            if id != 0 {
                self.events.push(PortalEvent::OnAdded { position: pos, id });
                if trigger_fire && id == FIRE_ID {
                    self.fire_on_added(pos)?;
                }
            }
            Ok(true)
        }

        /// Native `yq.c` fire placement fallback.
        fn fire_on_added(&mut self, pos: Pos) -> DimensionsResult<()> {
            let below = shifted(pos, 0, -1, 0)?;
            if self.block(below) == OBSIDIAN_ID && activate_inner(self, pos.0, pos.1, pos.2)? {
                self.portal_activated = true;
                return Ok(());
            }
            if is_normal_cube(self.block(below)) || neighbor_flammable(self.grid, pos) {
                // `fd.c` scheduling is gated out in the one-chunk synthetic
                // world, so the fire stays planted with an empty queue.
                self.scheduled.push(pos);
                return Ok(());
            }
            self.set_block(pos, 0, false, false)?;
            Ok(())
        }
    }

    /// Bounded opaque-full-cube predicate for blocks occurring in portal
    /// scenes (native `fd.h`: solid material and opaque cube block).
    pub(crate) fn is_normal_cube(id: u8) -> bool {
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
                | 21
                | 22
                | 23
                | 24
                | 35
                | 41
                | 42
                | 45
                | 48
                | 49
                | 56
                | 57
                | 61
                | 62
                | 73
                | 74
                | 79
                | 80
                | 81
                | 82
                | 87
                | 88
                | 89
        )
    }

    fn neighbor_flammable(grid: &Grid, pos: Pos) -> bool {
        const OFFSETS: [(i32, i32, i32); 6] = [
            (1, 0, 0),
            (-1, 0, 0),
            (0, -1, 0),
            (0, 1, 0),
            (0, 0, -1),
            (0, 0, 1),
        ];
        OFFSETS.iter().any(|offset| {
            flammability(block_id(
                grid,
                shifted(pos, offset.0, offset.1, offset.2).unwrap_or(pos),
            )) > 0
        })
    }

    /// Native `ak.a_(fd,x,y,z)`: scan exactly as the bytecode does,
    /// including skipping the four geometric frame corners.
    fn activate_inner(rec: &mut Recorder<'_>, x: i32, y: i32, z: i32) -> DimensionsResult<bool> {
        let block = |pos: Pos| block_id(rec.grid, pos);
        let x_side: i32 =
            i32::from(block((x - 1, y, z)) == OBSIDIAN_ID || block((x + 1, y, z)) == OBSIDIAN_ID);
        let z_side: i32 =
            i32::from(block((x, y, z - 1)) == OBSIDIAN_ID || block((x, y, z + 1)) == OBSIDIAN_ID);
        if x_side == z_side {
            return Ok(false);
        }
        let mut ox = x;
        let mut oz = z;
        if block((x - x_side, y, z - z_side)) == 0 {
            ox -= x_side;
            oz -= z_side;
        }
        for i in -1..=2_i32 {
            for j in -1..=3_i32 {
                let border = i == -1 || i == 2 || j == -1 || j == 3;
                let corner = (i == -1 || i == 2) && (j == -1 || j == 3);
                if corner {
                    continue;
                }
                let pos = (ox + x_side * i, y + j, oz + z_side * i);
                let id = block(pos);
                if border {
                    if id != OBSIDIAN_ID {
                        return Ok(false);
                    }
                } else if id != 0 && id != FIRE_ID {
                    return Ok(false);
                }
            }
        }
        for i in 0..2_i32 {
            for j in 0..3_i32 {
                rec.set_block(
                    (ox + x_side * i, y + j, oz + z_side * i),
                    PORTAL_ID,
                    true,
                    false,
                )?;
            }
        }
        Ok(true)
    }

    fn validate_centre(pos: Pos) -> DimensionsResult<()> {
        if !in_world(pos) {
            return Err(DimensionsError::InvalidPosition);
        }
        Ok(())
    }

    /// Direct native `ak.a_` activation at a fire/air cell.
    pub fn try_activate_portal(
        grid: &mut BTreeMap<Pos, (u8, u8)>,
        x: i32,
        y: i32,
        z: i32,
    ) -> DimensionsResult<PortalOutcome> {
        validate_centre((x, y, z))?;
        let mut rec = Recorder::new(grid);
        let activated = activate_inner(&mut rec, x, y, z)?;
        Ok(PortalOutcome {
            activated,
            destroyed: false,
            events: rec.events,
            writes: rec.writes,
        })
    }

    /// Native `ye.a` flint click: place fire on the clicked face (side
    /// 0=-y, 1=+y, 2=-z, 3=+z, 4=-x, 5=+x), then `yq.c` may activate the
    /// portal, schedule the fire, or remove it when unsupported. The
    /// caller accounts for the flint-and-steel damage, which `ye.a`
    /// applies unconditionally.
    pub fn ignite_with_flint(
        grid: &mut BTreeMap<Pos, (u8, u8)>,
        click: Pos,
        side: i32,
        sound_rng: &mut JavaRandom,
    ) -> DimensionsResult<IgniteOutcome> {
        let offset = match side {
            0 => (0, -1, 0),
            1 => (0, 1, 0),
            2 => (0, 0, -1),
            3 => (0, 0, 1),
            4 => (-1, 0, 0),
            5 => (1, 0, 0),
            _ => return Err(DimensionsError::InvalidPosition),
        };
        let target = shifted(click, offset.0, offset.1, offset.2)?;
        validate_centre(target)?;
        let mut rec = Recorder::new(grid);
        let mut placed_fire = false;
        if rec.block(target) == 0 {
            let pitch = sound_rng.next_float() * 0.4_f32 + 0.8_f32;
            rec.events.push(PortalEvent::Sound {
                x: f64::from(target.0) + 0.5,
                y: f64::from(target.1) + 0.5,
                z: f64::from(target.2) + 0.5,
                name: "fire.ignite",
                volume: 1.0,
                pitch,
            });
            rec.set_block(target, FIRE_ID, false, true)?;
            placed_fire = true;
        }
        Ok(IgniteOutcome {
            result: true,
            placed_fire,
            activated: rec.portal_activated,
            scheduled: !rec.scheduled.is_empty(),
            events: rec.events,
            writes: rec.writes,
        })
    }

    /// Recorded removal of a block (`fd.f(pos,0)` in the synthetic
    /// oracle), used to model breaking a frame block before the portal
    /// neighbour check.
    pub fn remove_block(
        grid: &mut BTreeMap<Pos, (u8, u8)>,
        pos: Pos,
    ) -> DimensionsResult<PortalOutcome> {
        validate_centre(pos)?;
        let was_portal = block_id(grid, pos) == PORTAL_ID;
        let mut rec = Recorder::new(grid);
        rec.set_block(pos, 0, false, false)?;
        Ok(PortalOutcome {
            activated: false,
            destroyed: was_portal,
            events: rec.events,
            writes: rec.writes,
        })
    }

    /// Native `ak.b(fd,x,y,z,side)` neighbour-changed destruction check
    /// for the portal cell at `pos`.
    pub fn portal_neighbor_changed(
        grid: &mut BTreeMap<Pos, (u8, u8)>,
        pos: Pos,
    ) -> DimensionsResult<PortalOutcome> {
        validate_centre(pos)?;
        let (x, y, z) = pos;
        let block = |p: Pos| block_id(grid, p);
        let was_portal = block(pos) == PORTAL_ID;
        let (mut axis_x, mut axis_z) = (0_i32, 1_i32);
        if block((x - 1, y, z)) == PORTAL_ID || block((x + 1, y, z)) == PORTAL_ID {
            axis_x = 1;
            axis_z = 0;
        }
        let mut bottom_y = y;
        while block((x, bottom_y - 1, z)) == PORTAL_ID {
            bottom_y -= 1;
        }
        let destroy = if block((x, bottom_y - 1, z)) != OBSIDIAN_ID {
            true
        } else {
            let mut height = 1_i32;
            while height < 4 && block((x, bottom_y + height, z)) == PORTAL_ID {
                height += 1;
            }
            if height != 3 || block((x, bottom_y + height, z)) != OBSIDIAN_ID {
                true
            } else {
                let along_x =
                    block((x - 1, y, z)) == PORTAL_ID || block((x + 1, y, z)) == PORTAL_ID;
                let along_z =
                    block((x, y, z - 1)) == PORTAL_ID || block((x, y, z + 1)) == PORTAL_ID;
                if along_x && along_z {
                    true
                } else {
                    let keep = (block((x + axis_x, y, z + axis_z)) == OBSIDIAN_ID
                        && block((x - axis_x, y, z - axis_z)) == PORTAL_ID)
                        || (block((x - axis_x, y, z - axis_z)) == OBSIDIAN_ID
                            && block((x + axis_x, y, z + axis_z)) == PORTAL_ID);
                    !keep
                }
            }
        };
        let mut rec = Recorder::new(grid);
        if destroy {
            rec.set_block(pos, 0, false, false)?;
        }
        Ok(PortalOutcome {
            activated: false,
            destroyed: was_portal && destroy,
            events: rec.events,
            writes: rec.writes,
        })
    }

    /// Player-like contact state for native `ak.a` -> `gs.S()`.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct PortalContactEntity {
        pub time_in_portal: i32,
        pub in_portal: bool,
        pub riding: bool,
        pub ridden: bool,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct PortalContactOutcome {
        pub called_player_s: bool,
        pub time_in_portal: i32,
        pub in_portal: bool,
    }

    /// Native `ak.a(fd,x,y,z,entity)`: when the entity is neither riding
    /// nor ridden, `gs.S()` refreshes the portal timer to 10, or sets the
    /// in-portal flag when the timer is not positive.
    pub fn portal_contact(
        entity: &mut PortalContactEntity,
        cell: Pos,
    ) -> DimensionsResult<PortalContactOutcome> {
        validate_centre(cell)?;
        let called_player_s = !entity.riding && !entity.ridden;
        if called_player_s {
            if entity.time_in_portal > 0 {
                entity.time_in_portal = 10;
            } else {
                entity.in_portal = true;
            }
        }
        Ok(PortalContactOutcome {
            called_player_s,
            time_in_portal: entity.time_in_portal,
            in_portal: entity.in_portal,
        })
    }

    /// Count portal cells in the 2x3 interior of a frame whose minimum
    /// corner is `origin`.
    #[must_use]
    pub fn count_portal_cells(grid: &Grid, origin: Pos, along_x: bool) -> usize {
        let mut count = 0;
        for i in 0..2 {
            for j in 0..3 {
                let pos = if along_x {
                    (origin.0 + 1 + i, origin.1 + 1 + j, origin.2)
                } else {
                    (origin.0, origin.1 + 1 + j, origin.2 + 1 + i)
                };
                if block_id(grid, pos) == PORTAL_ID {
                    count += 1;
                }
            }
        }
        count
    }

    /// `x,y,z=id` cells joined by `|`, in native y/z/x listing order.
    pub fn cells_text(
        grid: &Grid,
        origin: Pos,
        dx: i32,
        dy: i32,
        dz: i32,
    ) -> DimensionsResult<String> {
        if dx <= 0 || dy <= 0 || dz <= 0 {
            return Err(DimensionsError::InvalidPosition);
        }
        let mut text = String::new();
        for yy in origin.1
            ..origin
                .1
                .checked_add(dy)
                .ok_or(DimensionsError::CoordinateOverflow)?
        {
            for zz in origin.2
                ..origin
                    .2
                    .checked_add(dz)
                    .ok_or(DimensionsError::CoordinateOverflow)?
            {
                for xx in origin.0
                    ..origin
                        .0
                        .checked_add(dx)
                        .ok_or(DimensionsError::CoordinateOverflow)?
                {
                    if !text.is_empty() {
                        text.push('|');
                    }
                    text.push_str(&format!("{xx},{yy},{zz}={}", block_id(grid, (xx, yy, zz))));
                }
            }
        }
        Ok(text)
    }

    /// Metadata at a position (re-exported helper for probes).
    #[must_use]
    pub fn metadata_at(grid: &Grid, pos: Pos) -> u8 {
        block_meta(grid, pos)
    }
}

// ---------------------------------------------------------------------------
// Travel: byte-derived 8:1 scaling (Minecraft.m is not executed) plus the
// real `ur` teleporter behaviour: find (ur.b), create (ur.c), transfer
// (ur.a) over a destination grid.
// ---------------------------------------------------------------------------

pub mod travel {
    use super::portal::{PortalEvent, PortalWrite, Recorder};
    use super::{DimensionsError, DimensionsResult, Grid, Pos, block_id, floor_block, in_world};
    use crate::java_random::JavaRandom;
    use std::collections::BTreeMap;

    /// World-provider class for a dimension id: `xa.a(0)->rh`,
    /// `xa.a(-1)->wd`; `ay` (1) is a factory-string pin only.
    pub fn provider_name(dimension: i32) -> DimensionsResult<&'static str> {
        match dimension {
            0 => Ok("rh"),
            -1 => Ok("wd"),
            1 => Ok("ay"),
            _ => Err(DimensionsError::InvalidDimension),
        }
    }

    /// Scale a position between Overworld and Nether from the
    /// `Minecraft.m()` bytecode: divide x/z by 8 towards the Nether,
    /// multiply by 8 towards the Overworld; y is unchanged.
    pub fn scale_travel(
        position: [f64; 3],
        from_dim: i32,
        to_dim: i32,
    ) -> DimensionsResult<[f64; 3]> {
        if position.iter().any(|v| !v.is_finite()) {
            return Err(DimensionsError::NonFiniteValue);
        }
        let scaled = match (from_dim, to_dim) {
            (0, -1) => [position[0] / 8.0, position[1], position[2] / 8.0],
            (-1, 0) => [position[0] * 8.0, position[1], position[2] * 8.0],
            _ => return Err(DimensionsError::InvalidDimension),
        };
        if scaled.iter().any(|v| !v.is_finite()) {
            return Err(DimensionsError::NonFiniteValue);
        }
        Ok(scaled)
    }

    /// Player-like entity for travel: position is the `sn.aM/aN/aO`
    /// triple, set through `sn.c` (which adds the eye height to y).
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct TravelEntity {
        pub position: [f64; 3],
        pub motion: [f64; 3],
        pub yaw: f32,
        pub pitch: f32,
        pub eye_height: f32,
    }

    impl TravelEntity {
        pub fn player(position: [f64; 3], yaw: f32, pitch: f32) -> DimensionsResult<Self> {
            Self::new(position, [0.0; 3], yaw, pitch, 1.8)
        }

        pub fn new(
            position: [f64; 3],
            motion: [f64; 3],
            yaw: f32,
            pitch: f32,
            eye_height: f32,
        ) -> DimensionsResult<Self> {
            if position.iter().any(|v| !v.is_finite())
                || motion.iter().any(|v| !v.is_finite())
                || !yaw.is_finite()
                || !pitch.is_finite()
                || !eye_height.is_finite()
            {
                return Err(DimensionsError::NonFiniteValue);
            }
            Ok(Self {
                position,
                motion,
                yaw,
                pitch,
                eye_height,
            })
        }

        /// Native `sn.c(x,y,z,yaw,pitch)`: y gains the eye height and
        /// rotations wrap by 360 degrees.
        fn set_position_c(&mut self, x: f64, y: f64, z: f64, yaw: f32, pitch: f32) {
            self.position = [x, y + f64::from(self.eye_height), z];
            self.yaw = yaw % 360.0;
            self.pitch = pitch % 360.0;
        }
    }

    #[derive(Debug, Clone, PartialEq)]
    pub struct MakePortalOutcome {
        pub events: Vec<PortalEvent>,
        pub writes: Vec<PortalWrite>,
        pub origin: Pos,
        pub orientation: i32,
    }

    #[derive(Debug, Clone, PartialEq)]
    pub struct TravelOutcome {
        pub found_before: bool,
        pub created: bool,
        pub found_after: bool,
        pub events: Vec<PortalEvent>,
        pub writes: Vec<PortalWrite>,
    }

    fn portal_segments(grid: &Grid) -> Vec<(i32, i32, i32, i32)> {
        // (x, z, bottom, top) for each contiguous portal run in a column.
        let mut columns: BTreeMap<(i32, i32), Vec<i32>> = BTreeMap::new();
        for (&(x, y, z), &(id, _)) in grid {
            if id == crate::dimensions::portal::PORTAL_ID && in_world((x, y, z)) {
                columns.entry((x, z)).or_default().push(y);
            }
        }
        let mut segments = Vec::new();
        for ((x, z), mut ys) in columns {
            ys.sort_unstable();
            let mut start = ys[0];
            let mut prev = ys[0];
            for &y in &ys[1..] {
                if y == prev + 1 {
                    prev = y;
                } else {
                    segments.push((x, z, start, prev));
                    start = y;
                    prev = y;
                }
            }
            segments.push((x, z, start, prev));
        }
        segments
    }

    /// Native `ur.b` candidate search without mutating the entity.
    /// Candidates are the bottom cell of each contiguous portal run;
    /// encounter order is x asc, z asc, then topmost run first, with a
    /// strict `<` replacement rule, exactly as the nested native loops.
    pub fn find_portal(grid: &Grid, position: [f64; 3]) -> DimensionsResult<Option<Pos>> {
        if position.iter().any(|v| !v.is_finite()) {
            return Err(DimensionsError::NonFiniteValue);
        }
        let ent_x = floor_block(position[0])?;
        let ent_z = floor_block(position[2])?;
        let x_lo = ent_x
            .checked_sub(128)
            .ok_or(DimensionsError::CoordinateOverflow)?;
        let x_hi = ent_x
            .checked_add(128)
            .ok_or(DimensionsError::CoordinateOverflow)?;
        let z_lo = ent_z
            .checked_sub(128)
            .ok_or(DimensionsError::CoordinateOverflow)?;
        let z_hi = ent_z
            .checked_add(128)
            .ok_or(DimensionsError::CoordinateOverflow)?;
        let mut segments: Vec<(i32, i32, i32, i32)> = portal_segments(grid)
            .into_iter()
            .filter(|(x, z, _, _)| *x >= x_lo && *x <= x_hi && *z >= z_lo && *z <= z_hi)
            .collect();
        segments.sort_by_key(|segment| (segment.0, segment.1, -segment.3));
        let mut best: Option<(f64, Pos)> = None;
        for (x, z, bottom, _) in segments {
            let dx = f64::from(x) + 0.5 - position[0];
            let dy = f64::from(bottom) + 0.5 - position[1];
            let dz = f64::from(z) + 0.5 - position[2];
            let dist = dx * dx + dy * dy + dz * dz;
            if best.is_none_or(|(best_dist, _)| dist < best_dist) {
                best = Some((dist, (x, bottom, z)));
            }
        }
        Ok(best.map(|(_, pos)| pos))
    }

    /// Native `ur.b`: teleport the entity to the best portal found
    /// within radius 128, centre-adjusted towards neighbouring portal
    /// cells, with yaw kept, pitch 0 and motion zeroed.
    pub fn teleport_to_portal(grid: &Grid, entity: &mut TravelEntity) -> DimensionsResult<bool> {
        let Some((bx, by, bz)) = find_portal(grid, entity.position)? else {
            return Ok(false);
        };
        let mut px = f64::from(bx) + 0.5;
        let mut pz = f64::from(bz) + 0.5;
        let py = f64::from(by) + 0.5;
        if block_id(grid, (bx - 1, by, bz)) == crate::dimensions::portal::PORTAL_ID {
            px -= 0.5;
        }
        if block_id(grid, (bx + 1, by, bz)) == crate::dimensions::portal::PORTAL_ID {
            px += 0.5;
        }
        if block_id(grid, (bx, by, bz - 1)) == crate::dimensions::portal::PORTAL_ID {
            pz -= 0.5;
        }
        if block_id(grid, (bx, by, bz + 1)) == crate::dimensions::portal::PORTAL_ID {
            pz += 0.5;
        }
        let yaw = entity.yaw;
        entity.set_position_c(px, py, pz, yaw, 0.0);
        entity.motion = [0.0; 3];
        Ok(true)
    }

    fn material_supports_floor(grid: &Grid, pos: Pos) -> bool {
        // Native validity for the cell below a creation candidate uses
        // `fd.f(pos).a()`: true for solid materials, false for air and
        // the liquid materials in the fixed scenes.
        let id = block_id(grid, pos);
        id != 0 && !(8..=11).contains(&id)
    }

    fn is_air(grid: &Grid, pos: Pos) -> bool {
        block_id(grid, pos) == 0
    }

    fn orientation_axes(orientation: i32, flip_by_four: bool) -> (i32, i32) {
        let mut ax = orientation % 2;
        let mut az = 1 - ax;
        if flip_by_four && orientation % 4 >= 2 {
            ax = -ax;
            az = -az;
        }
        (ax, az)
    }

    fn search_creation_site(
        grid: &Grid,
        position: [f64; 3],
        start_dir: i32,
        phase_a: bool,
    ) -> DimensionsResult<(f64, Pos, i32)> {
        let ent = (
            floor_block(position[0])?,
            floor_block(position[1])?,
            floor_block(position[2])?,
        );
        let (mut best_dist, mut best, mut best_orientation) = (-1.0_f64, ent, 0_i32);
        let dir_count = if phase_a { 4 } else { 2 };
        for x in ent.0 - 16..=ent.0 + 16 {
            let dx = f64::from(x) + 0.5 - position[0];
            for z in ent.2 - 16..=ent.2 + 16 {
                let dz = f64::from(z) + 0.5 - position[2];
                let mut y = 127_i32;
                while y >= 0 {
                    if is_air(grid, (x, y, z)) {
                        while y > 0 && is_air(grid, (x, y - 1, z)) {
                            y -= 1;
                        }
                        'orientations: for dir in start_dir..start_dir + dir_count {
                            let (ax, az) = orientation_axes(dir, phase_a);
                            for i in 0..3_i32 {
                                for j in 0..4_i32 {
                                    for k in -1..4_i32 {
                                        let cx = x + (j - 1) * ax + i * az;
                                        let cy = y + k;
                                        let cz = z + (j - 1) * az - i * ax;
                                        let valid = if k < 0 {
                                            material_supports_floor(grid, (cx, cy, cz))
                                        } else {
                                            is_air(grid, (cx, cy, cz))
                                        };
                                        if !valid {
                                            break 'orientations;
                                        }
                                    }
                                }
                            }
                            let dy = f64::from(y) + 0.5 - position[1];
                            let dist = dx * dx + dy * dy + dz * dz;
                            if best_dist < 0.0 || dist < best_dist {
                                best_dist = dist;
                                best = (x, y, z);
                                best_orientation = if phase_a { dir % 4 } else { dir % 2 };
                            }
                        }
                    }
                    y -= 1;
                }
            }
        }
        Ok((best_dist, best, best_orientation))
    }

    /// Native `ur.c`: search radius 16 for a buildable site (phase A,
    /// then the two-orientation phase B when nothing was found), clear
    /// and clamp when no site was found, then build the frame four
    /// times with the neighbour-suppression flag set. Always returns
    /// true natively.
    pub fn make_portal(
        grid: &mut BTreeMap<Pos, (u8, u8)>,
        entity: &TravelEntity,
        teleporter_rng: &mut JavaRandom,
    ) -> DimensionsResult<MakePortalOutcome> {
        if entity.position.iter().any(|v| !v.is_finite()) {
            return Err(DimensionsError::NonFiniteValue);
        }
        let ent_x = floor_block(entity.position[0])?;
        let ent_z = floor_block(entity.position[2])?;
        if ent_x.abs() > 30_000_000 || ent_z.abs() > 30_000_000 {
            return Err(DimensionsError::InvalidPosition);
        }
        let start_dir = teleporter_rng
            .next_int_bound(4)
            .map_err(|_| DimensionsError::Unsupported)?;
        let (best_dist, mut best, orientation) = {
            let (dist, pos, orient) = search_creation_site(grid, entity.position, start_dir, true)?;
            if dist >= 0.0 {
                (dist, pos, orient)
            } else {
                search_creation_site(grid, entity.position, start_dir, false)?
            }
        };
        let (ax, az) = orientation_axes(orientation, true);
        let mut rec = Recorder::new(grid);
        if best_dist < 0.0 {
            best.1 = best.1.clamp(70, 118);
            for u in -1..=1_i32 {
                for v in 1..=2_i32 {
                    for w in -1..=2_i32 {
                        let pos = (
                            best.0 + (v - 1) * ax + u * az,
                            best.1 + w,
                            best.2 + (v - 1) * az - u * ax,
                        );
                        rec.set_block(pos, u8::from(w < 0), false, false)?;
                    }
                }
            }
        }
        for _ in 0..4 {
            for a in 0..4_i32 {
                for b in -1..4_i32 {
                    let border = a == 0 || a == 3 || b == -1 || b == 3;
                    let pos = (best.0 + (a - 1) * ax, best.1 + b, best.2 + (a - 1) * az);
                    let id = if border {
                        crate::dimensions::portal::OBSIDIAN_ID
                    } else {
                        crate::dimensions::portal::PORTAL_ID
                    };
                    rec.set_block(pos, id, true, false)?;
                }
            }
        }
        Ok(MakePortalOutcome {
            events: rec.events,
            writes: rec.writes,
            origin: best,
            orientation,
        })
    }

    /// Native `ur.a`: find, otherwise create then find again.
    pub fn travel_via_portal(
        grid: &mut BTreeMap<Pos, (u8, u8)>,
        entity: &mut TravelEntity,
        teleporter_rng: &mut JavaRandom,
    ) -> DimensionsResult<TravelOutcome> {
        let found_before = teleport_to_portal(grid, entity)?;
        if found_before {
            return Ok(TravelOutcome {
                found_before,
                created: false,
                found_after: true,
                events: Vec::new(),
                writes: Vec::new(),
            });
        }
        let made = make_portal(grid, entity, teleporter_rng)?;
        let found_after = teleport_to_portal(grid, entity)?;
        Ok(TravelOutcome {
            found_before,
            created: true,
            found_after,
            events: made.events,
            writes: made.writes,
        })
    }
}

// ---------------------------------------------------------------------------
// Transport: `fz` boat and `yl` minecart (type 0) ticks for the fixed
// C01 scenes over the grid. Movement follows `sn.b(DDD)` axis clipping
// for full-cube colliders; liquids and rails do not collide.
// ---------------------------------------------------------------------------

pub mod transport {
    use super::{DimensionsError, DimensionsResult, Grid, block_id, block_meta, floor_block};
    use crate::java_random::JavaRandom;

    pub const STONE_ID: u8 = 1;
    pub const WATER_STILL_ID: u8 = 9;
    pub const RAIL_ID: u8 = 66;
    pub const POWERED_RAIL_ID: u8 = 27;
    pub const DETECTOR_RAIL_ID: u8 = 28;
    pub const WOOD_ITEM_ID: u16 = 5;
    pub const STICK_ITEM_ID: u16 = 280;

    /// Rider entity state shared by boat/minecart mounts.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct RiderState {
        pub motion: [f64; 3],
        pub position: [f64; 3],
        pub yaw: f32,
        pub pitch: f32,
        pub riding: bool,
        pub dead: bool,
    }

    impl RiderState {
        pub fn new(
            motion: [f64; 3],
            position: [f64; 3],
            yaw: f32,
            pitch: f32,
        ) -> DimensionsResult<Self> {
            if motion.iter().any(|v| !v.is_finite())
                || position.iter().any(|v| !v.is_finite())
                || !yaw.is_finite()
                || !pitch.is_finite()
            {
                return Err(DimensionsError::NonFiniteValue);
            }
            Ok(Self {
                motion,
                position,
                yaw,
                pitch,
                riding: false,
                dead: false,
            })
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct DropItem {
        pub item_id: u16,
        pub count: u8,
        pub damage: u16,
    }

    #[derive(Debug, Clone, PartialEq)]
    pub enum TransportEvent {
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

    #[derive(Debug, Clone, PartialEq)]
    struct Body {
        position: [f64; 3],
        previous_position: [f64; 3],
        motion: [f64; 3],
        yaw: f32,
        pitch: f32,
        previous_yaw: f32,
        bbox: [f64; 6],
        width: f32,
        height: f32,
        eye_height: f32,
        y_offset: f32,
        on_ground: bool,
        collided_horizontal: bool,
        in_water: bool,
        sn_c_flag: bool,
        tick_age: u32,
    }

    impl Body {
        fn new(constructor_position: [f64; 3], width: f32, height: f32) -> Self {
            let eye_height = height / 2.0;
            let mut body = Self {
                position: [
                    constructor_position[0],
                    constructor_position[1] + f64::from(eye_height),
                    constructor_position[2],
                ],
                previous_position: constructor_position,
                motion: [0.0; 3],
                yaw: 0.0,
                pitch: 0.0,
                previous_yaw: 0.0,
                bbox: [0.0; 6],
                width,
                height,
                eye_height,
                y_offset: 0.0,
                on_ground: false,
                collided_horizontal: false,
                in_water: false,
                sn_c_flag: true,
                tick_age: 0,
            };
            body.set_position_e(body.position[0], body.position[1], body.position[2]);
            body
        }

        /// Native `sn.e(x,y,z)`: set position and rebuild the bbox.
        fn set_position_e(&mut self, x: f64, y: f64, z: f64) {
            self.position = [x, y, z];
            let half = f64::from(self.width / 2.0);
            let min_y = y - f64::from(self.eye_height) + f64::from(self.y_offset);
            self.bbox = [
                x - half,
                min_y,
                z - half,
                x + half,
                min_y + f64::from(self.height),
                z + half,
            ];
        }

        fn sync_position_from_bbox(&mut self) {
            self.position = [
                (self.bbox[0] + self.bbox[3]) / 2.0,
                self.bbox[1] + f64::from(self.eye_height) - f64::from(self.y_offset),
                (self.bbox[2] + self.bbox[5]) / 2.0,
            ];
        }

        fn translate_bbox(&mut self, dx: f64, dy: f64, dz: f64) {
            self.bbox[0] += dx;
            self.bbox[3] += dx;
            self.bbox[1] += dy;
            self.bbox[4] += dy;
            self.bbox[2] += dz;
            self.bbox[5] += dz;
        }
    }

    fn is_full_cube_collider(id: u8) -> bool {
        // Bounded to the opaque full-cube blocks of the fixed scenes and
        // their common solid neighbours; liquids, rails, fire and portal
        // blocks have no collision box in the native table.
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
                | 21
                | 22
                | 23
                | 24
                | 35
                | 41
                | 42
                | 45
                | 48
                | 49
                | 56
                | 57
                | 61
                | 62
                | 73
                | 74
                | 79
                | 80
                | 81
                | 82
                | 87
                | 88
                | 89
        )
    }

    fn expanded_bbox(bbox: [f64; 6], dx: f64, dy: f64, dz: f64) -> [f64; 6] {
        // Native `eq.a(dx,dy,dz)`: grow only the faces towards the motion.
        [
            bbox[0] + if dx < 0.0 { dx } else { 0.0 },
            bbox[1] + if dy < 0.0 { dy } else { 0.0 },
            bbox[2] + if dz < 0.0 { dz } else { 0.0 },
            bbox[3] + if dx > 0.0 { dx } else { 0.0 },
            bbox[4] + if dy > 0.0 { dy } else { 0.0 },
            bbox[5] + if dz > 0.0 { dz } else { 0.0 },
        ]
    }

    fn boxes_overlap(a: [f64; 6], b: [f64; 6]) -> bool {
        b[3] > a[0] && b[0] < a[3] && b[4] > a[1] && b[1] < a[4] && b[5] > a[2] && b[2] < a[5]
    }

    fn collision_boxes(grid: &Grid, expanded: [f64; 6]) -> DimensionsResult<Vec<[f64; 6]>> {
        let x_lo = floor_block(expanded[0])?;
        let x_hi = floor_block(expanded[3])?;
        let y_lo = floor_block(expanded[1])?;
        let y_hi = floor_block(expanded[4])?;
        let z_lo = floor_block(expanded[2])?;
        let z_hi = floor_block(expanded[5])?;
        let cells = (i64::from(x_hi) - i64::from(x_lo) + 1)
            .checked_mul(i64::from(y_hi) - i64::from(y_lo) + 1)
            .and_then(|xy| xy.checked_mul(i64::from(z_hi) - i64::from(z_lo) + 1))
            .ok_or(DimensionsError::CoordinateOverflow)?;
        if cells > 1_000_000 {
            return Err(DimensionsError::Unsupported);
        }
        let mut boxes = Vec::new();
        for x in x_lo..=x_hi {
            for y in y_lo..=y_hi {
                for z in z_lo..=z_hi {
                    if is_full_cube_collider(block_id(grid, (x, y, z))) {
                        let cell_box = [
                            f64::from(x),
                            f64::from(y),
                            f64::from(z),
                            f64::from(x) + 1.0,
                            f64::from(y) + 1.0,
                            f64::from(z) + 1.0,
                        ];
                        if boxes_overlap(cell_box, expanded) {
                            boxes.push(cell_box);
                        }
                    }
                }
            }
        }
        Ok(boxes)
    }

    // Native `eq` offset clipping: receiver is the collision box,
    // argument is the entity box.
    fn clip_x(collision: [f64; 6], entity: [f64; 6], mut offset: f64) -> f64 {
        if entity[4] <= collision[1] || entity[1] >= collision[4] {
            return offset;
        }
        if entity[5] <= collision[2] || entity[2] >= collision[5] {
            return offset;
        }
        if offset > 0.0 {
            if entity[3] <= collision[0] {
                let value = collision[0] - entity[3];
                if value < offset {
                    offset = value;
                }
            }
        } else if offset < 0.0 && entity[0] >= collision[3] {
            let value = collision[3] - entity[0];
            if value > offset {
                offset = value;
            }
        }
        offset
    }

    fn clip_y(collision: [f64; 6], entity: [f64; 6], mut offset: f64) -> f64 {
        if entity[3] <= collision[0] || entity[0] >= collision[3] {
            return offset;
        }
        if entity[5] <= collision[2] || entity[2] >= collision[5] {
            return offset;
        }
        if offset > 0.0 {
            if entity[4] <= collision[1] {
                let value = collision[1] - entity[4];
                if value < offset {
                    offset = value;
                }
            }
        } else if offset < 0.0 && entity[1] >= collision[4] {
            let value = collision[4] - entity[1];
            if value > offset {
                offset = value;
            }
        }
        offset
    }

    fn clip_z(collision: [f64; 6], entity: [f64; 6], mut offset: f64) -> f64 {
        if entity[3] <= collision[0] || entity[0] >= collision[3] {
            return offset;
        }
        if entity[4] <= collision[1] || entity[1] >= collision[4] {
            return offset;
        }
        if offset > 0.0 {
            if entity[5] <= collision[2] {
                let value = collision[2] - entity[5];
                if value < offset {
                    offset = value;
                }
            }
        } else if offset < 0.0 && entity[2] >= collision[5] {
            let value = collision[5] - entity[2];
            if value > offset {
                offset = value;
            }
        }
        offset
    }

    fn move_body(
        grid: &Grid,
        body: &mut Body,
        dx_in: f64,
        dy_in: f64,
        dz_in: f64,
    ) -> DimensionsResult<()> {
        body.y_offset *= 0.4_f32;
        let (original_x, original_y, original_z) = (dx_in, dy_in, dz_in);
        let (mut dx, mut dy, mut dz) = (dx_in, dy_in, dz_in);
        let expanded = expanded_bbox(body.bbox, dx, dy, dz);
        let collisions = collision_boxes(grid, expanded)?;
        for collision in &collisions {
            dy = clip_y(*collision, body.bbox, dy);
        }
        body.translate_bbox(0.0, dy, 0.0);
        for collision in &collisions {
            dx = clip_x(*collision, body.bbox, dx);
        }
        body.translate_bbox(dx, 0.0, 0.0);
        for collision in &collisions {
            dz = clip_z(*collision, body.bbox, dz);
        }
        body.translate_bbox(0.0, 0.0, dz);
        body.sync_position_from_bbox();
        body.collided_horizontal = original_x != dx || original_z != dz;
        let collided_vertical = original_y != dy;
        body.on_ground = collided_vertical && original_y < 0.0;
        if original_x != dx {
            body.motion[0] = 0.0;
        }
        if original_y != dy {
            body.motion[1] = 0.0;
        }
        if original_z != dz {
            body.motion[2] = 0.0;
        }
        Ok(())
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Fluid {
        Water,
        Lava,
    }

    fn fluid_matches(id: u8, fluid: Fluid) -> bool {
        match fluid {
            Fluid::Water => matches!(id, 8 | 9),
            Fluid::Lava => matches!(id, 10 | 11),
        }
    }

    fn cell_range(min: f64, max: f64) -> DimensionsResult<(i32, i32)> {
        Ok((floor_block(min)?, floor_block(max + 1.0)?))
    }

    /// Native synthetic-world `fd.b(box, material)`: any matching fluid
    /// cell whose surface top reaches the box minimum.
    fn box_touches_fluid_surface(
        grid: &Grid,
        bbox: [f64; 6],
        fluid: Fluid,
    ) -> DimensionsResult<bool> {
        let (x_lo, x_hi) = cell_range(bbox[0], bbox[3])?;
        let (y_lo, y_hi) = cell_range(bbox[1], bbox[4])?;
        let (z_lo, z_hi) = cell_range(bbox[2], bbox[5])?;
        for x in x_lo..x_hi {
            for y in y_lo..y_hi {
                for z in z_lo..z_hi {
                    let pos = (x, y, z);
                    let id = block_id(grid, pos);
                    if id == 0 || !fluid_matches(id, fluid) {
                        continue;
                    }
                    let meta = block_meta(grid, pos);
                    let top = if meta < 8 {
                        f64::from(y) + 1.0 - f64::from(meta) / 8.0
                    } else {
                        f64::from(y) + 1.0
                    };
                    if top >= bbox[1] {
                        return Ok(true);
                    }
                }
            }
        }
        Ok(false)
    }

    fn transformed_box(bbox: [f64; 6], dx: f64, dy: f64, dz: f64, expand: f64) -> [f64; 6] {
        // eq.b(dx,dy,dz) contracts by the signed offsets, then
        // eq.e(expand) grows every face by `expand`.
        [
            bbox[0] - dx - expand,
            bbox[1] - dy - expand,
            bbox[2] - dz - expand,
            bbox[3] + dx + expand,
            bbox[4] + dy + expand,
            bbox[5] + dz + expand,
        ]
    }

    fn validate_body(body: &Body) -> DimensionsResult<()> {
        if body.position.iter().any(|v| !v.is_finite())
            || body.motion.iter().any(|v| !v.is_finite())
            || body.bbox.iter().any(|v| !v.is_finite())
            || body.position.iter().any(|v| v.abs() > 29_000_000.0)
            || body.motion.iter().any(|v| v.abs() > 1_000_000.0)
        {
            return Err(DimensionsError::NonFiniteValue);
        }
        Ok(())
    }

    fn wrap_yaw_diff(mut diff: f64) -> f64 {
        while diff >= 180.0 {
            diff -= 360.0;
        }
        while diff < -180.0 {
            diff += 360.0;
        }
        diff
    }

    fn set_rotation(body: &mut Body) {
        body.yaw %= 360.0;
        body.pitch %= 360.0;
    }

    // -- Boat ---------------------------------------------------------------

    #[derive(Debug, Clone, PartialEq)]
    pub struct BoatState {
        body: Body,
        damage: i32,
        hurt_timer: i32,
        damage_sign: i32,
        dead: bool,
        rider: Option<RiderState>,
        rng: JavaRandom,
    }

    impl BoatState {
        pub fn new(
            constructor_position: [f64; 3],
            motion: [f64; 3],
            rider_motion: Option<[f64; 3]>,
            rng: JavaRandom,
        ) -> DimensionsResult<Self> {
            if constructor_position.iter().any(|v| !v.is_finite())
                || motion.iter().any(|v| !v.is_finite())
            {
                return Err(DimensionsError::NonFiniteValue);
            }
            let mut body = Body::new(constructor_position, 1.5, 0.6);
            body.motion = motion;
            let rider = match rider_motion {
                Some(rider_motion) => {
                    let mut rider = RiderState::new(rider_motion, constructor_position, 0.0, 0.0)?;
                    rider.riding = true;
                    Some(rider)
                }
                None => None,
            };
            Ok(Self {
                body,
                damage: 0,
                hurt_timer: 0,
                damage_sign: 1,
                dead: false,
                rider,
                rng,
            })
        }

        #[must_use]
        pub fn position(&self) -> [f64; 3] {
            self.body.position
        }

        #[must_use]
        pub fn motion(&self) -> [f64; 3] {
            self.body.motion
        }

        #[must_use]
        pub fn yaw(&self) -> f32 {
            self.body.yaw
        }

        #[must_use]
        pub fn pitch(&self) -> f32 {
            self.body.pitch
        }

        #[must_use]
        pub fn bbox(&self) -> [f64; 6] {
            self.body.bbox
        }

        #[must_use]
        pub fn on_ground(&self) -> bool {
            self.body.on_ground
        }

        #[must_use]
        pub fn damage(&self) -> i32 {
            self.damage
        }

        #[must_use]
        pub fn hurt_timer(&self) -> i32 {
            self.hurt_timer
        }

        #[must_use]
        pub fn damage_sign(&self) -> i32 {
            self.damage_sign
        }

        #[must_use]
        pub const fn dead(&self) -> bool {
            self.dead
        }

        #[must_use]
        pub const fn rider_present(&self) -> bool {
            self.rider.is_some()
        }

        #[must_use]
        pub fn rider_motion(&self) -> Option<[f64; 3]> {
            self.rider.map(|rider| rider.motion)
        }

        #[must_use]
        pub fn rider_riding(&self) -> bool {
            self.rider.is_some_and(|rider| rider.riding)
        }

        /// Mount a rider (`fz.a(gs)` with no existing player rider).
        pub fn mount_rider(&mut self, rider: RiderState) -> DimensionsResult<bool> {
            if self.rider.is_some() {
                return Ok(true);
            }
            let mut rider = rider;
            rider.riding = true;
            self.rider = Some(rider);
            Ok(true)
        }
    }

    #[derive(Debug, Clone, Default, PartialEq)]
    pub struct BoatTickOutcome {
        pub events: Vec<TransportEvent>,
        pub drops: Vec<DropItem>,
        pub broke: bool,
    }

    #[derive(Debug, Clone, PartialEq)]
    pub struct BoatDamageOutcome {
        pub result: bool,
        pub drops: Vec<DropItem>,
    }

    fn boat_drop_items() -> Vec<DropItem> {
        let mut drops = Vec::new();
        for _ in 0..3 {
            drops.push(DropItem {
                item_id: WOOD_ITEM_ID,
                count: 1,
                damage: 0,
            });
        }
        for _ in 0..2 {
            drops.push(DropItem {
                item_id: STICK_ITEM_ID,
                count: 1,
                damage: 0,
            });
        }
        drops
    }

    /// Native `fz.a(attacker, amount)` on the controlling (B=false)
    /// synthetic world: damage grows by ten per point, breaks past 40
    /// with three wood and two stick drops and ejects the rider.
    pub fn boat_damage(boat: &mut BoatState, amount: i32) -> BoatDamageOutcome {
        if boat.dead {
            return BoatDamageOutcome {
                result: true,
                drops: Vec::new(),
            };
        }
        boat.damage_sign = boat.damage_sign.wrapping_neg();
        boat.hurt_timer = 10;
        boat.damage = boat.damage.wrapping_add(amount.wrapping_mul(10));
        let mut drops = Vec::new();
        if boat.damage > 40 {
            boat.rider = None;
            drops = boat_drop_items();
            boat.dead = true;
        }
        BoatDamageOutcome {
            result: true,
            drops,
        }
    }

    /// Whether the boat bbox touches water (`fd.b(bbox, ln.g)`).
    pub fn boat_in_water(grid: &Grid, boat: &BoatState) -> DimensionsResult<bool> {
        box_touches_fluid_surface(grid, boat.body.bbox, Fluid::Water)
    }

    fn boat_water_density(grid: &Grid, body: &Body) -> DimensionsResult<f64> {
        let mut density = 0.0_f64;
        for i in 0..5_i32 {
            let low = body.bbox[1] + (body.bbox[4] - body.bbox[1]) * f64::from(i) / 5.0 - 0.125;
            let high =
                body.bbox[1] + (body.bbox[4] - body.bbox[1]) * f64::from(i + 1) / 5.0 - 0.125;
            let slice = [
                body.bbox[0],
                low,
                body.bbox[2],
                body.bbox[3],
                high,
                body.bbox[5],
            ];
            if box_touches_fluid_surface(grid, slice, Fluid::Water)? {
                density += 1.0 / 5.0;
            }
        }
        Ok(density)
    }

    /// One native `fz.w_()` tick on the controlling path (the synthetic
    /// world has `fd.B == false`). Splash particles consume the boat's
    /// own `Random` stream exactly as the bytecode draws them.
    pub fn boat_tick(grid: &Grid, boat: &mut BoatState) -> DimensionsResult<BoatTickOutcome> {
        validate_body(&boat.body)?;
        if boat
            .rider
            .is_some_and(|rider| rider.motion.iter().any(|v| !v.is_finite()))
        {
            return Err(DimensionsError::NonFiniteValue);
        }
        // Pre-checks for bounded-scene exclusions, before any mutation.
        let water_probe = transformed_box(boat.body.bbox, 0.0, -0.4, 0.0, 0.001);
        let in_water_k = box_touches_fluid_surface(grid, water_probe, Fluid::Water)?;
        if in_water_k && !boat.body.in_water && !boat.body.sn_c_flag {
            return Err(DimensionsError::Unsupported);
        }
        let lava_probe = transformed_box(boat.body.bbox, -0.1, -0.4, -0.1, 0.0);
        if box_touches_fluid_surface(grid, lava_probe, Fluid::Lava)? {
            return Err(DimensionsError::Unsupported);
        }

        // sn.U() essentials for the fixed scenes.
        boat.body.tick_age = boat.body.tick_age.wrapping_add(1);
        boat.body.previous_position = boat.body.position;
        boat.body.previous_yaw = boat.body.yaw;
        boat.body.in_water = in_water_k;
        if boat.body.position[1] < -64.0 {
            boat.dead = true;
        }
        boat.body.sn_c_flag = false;

        if boat.hurt_timer > 0 {
            boat.hurt_timer -= 1;
        }
        if boat.damage > 0 {
            boat.damage -= 1;
        }
        boat.body.previous_position = boat.body.position;

        let density = boat_water_density(grid, &boat.body)?;
        if density < 1.0 {
            let lift = density * 2.0 - 1.0;
            boat.body.motion[1] += 0.039_999_999_105_930_33 * lift;
        } else {
            if boat.body.motion[1] < 0.0 {
                boat.body.motion[1] /= 2.0;
            }
            boat.body.motion[1] += 0.007_000_000_216_066_837;
        }
        if let Some(rider) = &boat.rider {
            boat.body.motion[0] += rider.motion[0] * 0.2;
            boat.body.motion[2] += rider.motion[2] * 0.2;
        }
        let limit = 0.4_f64;
        if boat.body.motion[0] < -limit {
            boat.body.motion[0] = -limit;
        }
        if boat.body.motion[0] > limit {
            boat.body.motion[0] = limit;
        }
        if boat.body.motion[2] < -limit {
            boat.body.motion[2] = -limit;
        }
        if boat.body.motion[2] > limit {
            boat.body.motion[2] = limit;
        }
        if boat.body.on_ground {
            boat.body.motion[0] *= 0.5;
            boat.body.motion[1] *= 0.5;
            boat.body.motion[2] *= 0.5;
        }
        let move_delta = boat.body.motion;
        move_body(
            grid,
            &mut boat.body,
            move_delta[0],
            move_delta[1],
            move_delta[2],
        )?;
        let speed = (boat.body.motion[0] * boat.body.motion[0]
            + boat.body.motion[2] * boat.body.motion[2])
            .sqrt();
        let mut outcome = BoatTickOutcome::default();
        if speed > 0.15 {
            let yaw_radians = f64::from(boat.body.yaw) * std::f64::consts::PI / 180.0;
            let cos_yaw = yaw_radians.cos();
            let sin_yaw = yaw_radians.sin();
            let mut i = 0_i32;
            while f64::from(i) < 1.0 + speed * 60.0 {
                let random_dir = f64::from(boat.rng.next_float() * 2.0 - 1.0);
                let sign = boat
                    .rng
                    .next_int_bound(2)
                    .map_err(|_| DimensionsError::Unsupported)?;
                let signed = f64::from(sign * 2 - 1) * 0.7;
                let (px, pz) = if boat.rng.next_boolean() {
                    (
                        boat.body.position[0] - cos_yaw * random_dir * 0.8 + sin_yaw * signed,
                        boat.body.position[2] - sin_yaw * random_dir * 0.8 - cos_yaw * signed,
                    )
                } else {
                    (
                        boat.body.position[0] + cos_yaw + sin_yaw * random_dir * 0.7,
                        boat.body.position[2] + sin_yaw - cos_yaw * random_dir * 0.7,
                    )
                };
                outcome.events.push(TransportEvent::Particle {
                    name: "splash",
                    x: px,
                    y: boat.body.position[1] - 0.125,
                    z: pz,
                    vx: boat.body.motion[0],
                    vy: boat.body.motion[1],
                    vz: boat.body.motion[2],
                });
                i += 1;
            }
        }
        if boat.body.collided_horizontal && speed > 0.15 {
            outcome.drops = boat_drop_items();
            outcome.broke = true;
            boat.dead = true;
        } else {
            boat.body.motion[0] *= 0.990_000_009_536_743_2;
            boat.body.motion[1] *= 0.949_999_988_079_071;
            boat.body.motion[2] *= 0.990_000_009_536_743_2;
        }
        boat.body.pitch = 0.0;
        let mut target_yaw = f64::from(boat.body.yaw);
        let dx = boat.body.previous_position[0] - boat.body.position[0];
        let dz = boat.body.previous_position[2] - boat.body.position[2];
        if dx * dx + dz * dz > 0.001 {
            target_yaw = f64::from((dz.atan2(dx) * 180.0 / std::f64::consts::PI) as f32);
        }
        let diff = wrap_yaw_diff(target_yaw - f64::from(boat.body.yaw)).clamp(-20.0, 20.0);
        boat.body.yaw = (f64::from(boat.body.yaw) + diff) as f32;
        set_rotation(&mut boat.body);
        Ok(outcome)
    }

    // -- Minecart ------------------------------------------------------------

    #[derive(Debug, Clone, PartialEq)]
    pub struct MinecartState {
        body: Body,
        cart_type: i32,
        damage: i32,
        hurt_timer: i32,
        damage_sign: i32,
        dead: bool,
        flipped_yaw: bool,
        rider: Option<RiderState>,
        rng: JavaRandom,
    }

    impl MinecartState {
        pub fn new(
            constructor_position: [f64; 3],
            motion: [f64; 3],
            cart_type: i32,
            rider_motion: Option<[f64; 3]>,
            rng: JavaRandom,
        ) -> DimensionsResult<Self> {
            if constructor_position.iter().any(|v| !v.is_finite())
                || motion.iter().any(|v| !v.is_finite())
            {
                return Err(DimensionsError::NonFiniteValue);
            }
            let mut body = Body::new(constructor_position, 0.98, 0.7);
            body.motion = motion;
            let rider = match rider_motion {
                Some(rider_motion) => {
                    let mut rider = RiderState::new(rider_motion, constructor_position, 0.0, 0.0)?;
                    rider.riding = true;
                    Some(rider)
                }
                None => None,
            };
            Ok(Self {
                body,
                cart_type,
                damage: 0,
                hurt_timer: 0,
                damage_sign: 1,
                dead: false,
                flipped_yaw: false,
                rider,
                rng,
            })
        }

        #[must_use]
        pub fn position(&self) -> [f64; 3] {
            self.body.position
        }

        #[must_use]
        pub fn motion(&self) -> [f64; 3] {
            self.body.motion
        }

        #[must_use]
        pub fn yaw(&self) -> f32 {
            self.body.yaw
        }

        #[must_use]
        pub fn pitch(&self) -> f32 {
            self.body.pitch
        }

        #[must_use]
        pub fn cart_type(&self) -> i32 {
            self.cart_type
        }

        #[must_use]
        pub fn damage(&self) -> i32 {
            self.damage
        }

        #[must_use]
        pub const fn rider_present(&self) -> bool {
            self.rider.is_some()
        }

        #[must_use]
        pub fn rider_riding(&self) -> bool {
            self.rider.is_some_and(|rider| rider.riding)
        }

        /// Mount a rider on a type-0 cart (`yl.a(gs)`).
        pub fn mount_rider(&mut self, rider: RiderState) -> DimensionsResult<bool> {
            if self.cart_type != 0 {
                return Err(DimensionsError::Unsupported);
            }
            if self.rider.is_some() {
                return Ok(true);
            }
            let mut rider = rider;
            rider.riding = true;
            self.rider = Some(rider);
            Ok(true)
        }
    }

    #[derive(Debug, Clone, Default, PartialEq)]
    pub struct MinecartTickOutcome {
        pub events: Vec<TransportEvent>,
    }

    fn is_rail_id(id: u8) -> bool {
        matches!(id, RAIL_ID | POWERED_RAIL_ID | DETECTOR_RAIL_ID)
    }

    fn rail_cell_at(grid: &Grid, position: [f64; 3]) -> DimensionsResult<(i32, i32, i32)> {
        let bx = floor_block(position[0])?;
        let by = floor_block(position[1])?;
        let bz = floor_block(position[2])?;
        let adjusted = if is_rail_id(block_id(grid, (bx, by - 1, bz))) {
            by - 1
        } else {
            by
        };
        Ok((bx, adjusted, bz))
    }

    /// Rail centre-line point for straight metas 0/1 (`yl.i`):
    /// returns None off-rail.
    fn rail_point(grid: &Grid, position: [f64; 3]) -> DimensionsResult<Option<[f64; 3]>> {
        let (bx, by, bz) = rail_cell_at(grid, position)?;
        if !is_rail_id(block_id(grid, (bx, by, bz))) {
            return Ok(None);
        }
        let meta = block_meta(grid, (bx, by, bz));
        let endpoints = match meta {
            0 => ((0, 0, -1), (0, 0, 1)),
            1 => ((-1, 0, 0), (1, 0, 0)),
            _ => return Err(DimensionsError::Unsupported),
        };
        let point = |endpoint: (i32, i32, i32)| {
            [
                f64::from(bx) + 0.5 + f64::from(endpoint.0) * 0.5,
                f64::from(by) + 0.5 + f64::from(endpoint.1) * 0.5,
                f64::from(bz) + 0.5 + f64::from(endpoint.2) * 0.5,
            ]
        };
        let p0 = point(endpoints.0);
        let p1 = point(endpoints.1);
        let seg_x = p1[0] - p0[0];
        let seg_y2 = (p1[1] - p0[1]) * 2.0;
        let seg_z = p1[2] - p0[2];
        let (x, factor) = if seg_x == 0.0 {
            (f64::from(bx) + 0.5, position[2] - f64::from(bz))
        } else {
            (
                p0[0] + seg_x * (position[0] - f64::from(bx)),
                position[0] - f64::from(bx),
            )
        };
        let mut result = [x, p0[1] + seg_y2 * factor, p0[2] + seg_z * factor];
        if seg_x == 0.0 {
            result[0] = p0[0] + seg_x * factor;
        }
        if seg_y2 < 0.0 {
            result[1] += 1.0;
        } else if seg_y2 > 0.0 {
            result[1] += 0.5;
        }
        Ok(Some(result))
    }

    fn minecart_yaw_update(cart: &mut MinecartState) {
        cart.body.pitch = 0.0;
        let dx = cart.body.previous_position[0] - cart.body.position[0];
        let dz = cart.body.previous_position[2] - cart.body.position[2];
        if dx * dx + dz * dz > 0.001 {
            cart.body.yaw = (dz.atan2(dx) * 180.0 / std::f64::consts::PI) as f32;
            if cart.flipped_yaw {
                cart.body.yaw += 180.0;
            }
        }
        let mut diff = f64::from(cart.body.yaw - cart.body.previous_yaw);
        diff = wrap_yaw_diff(diff);
        if !(-170.0..170.0).contains(&diff) {
            cart.body.yaw += 180.0;
            cart.flipped_yaw = !cart.flipped_yaw;
        }
        let yaw = cart.body.yaw;
        let pitch = cart.body.pitch;
        cart.body.yaw = yaw % 360.0;
        cart.body.pitch = pitch % 360.0;
    }

    /// One native `yl.w_()` tick for a type-0 cart on the controlling
    /// path. Straight rail metas 0/1 and the off-rail fall path are
    /// modelled; slopes, curves and powered/detector rails are outside
    /// the fixed C01 scenes and are rejected before any mutation.
    pub fn minecart_tick(
        grid: &Grid,
        cart: &mut MinecartState,
    ) -> DimensionsResult<MinecartTickOutcome> {
        validate_body(&cart.body)?;
        if cart.cart_type != 0 {
            return Err(DimensionsError::Unsupported);
        }
        if cart
            .rider
            .is_some_and(|rider| rider.motion.iter().any(|v| !v.is_finite()))
        {
            return Err(DimensionsError::NonFiniteValue);
        }
        let (bx, by, bz) = rail_cell_at(grid, cart.body.position)?;
        let rail_id = block_id(grid, (bx, by, bz));
        let rail_meta = block_meta(grid, (bx, by, bz));
        let on_rail = is_rail_id(rail_id);
        if on_rail && !(rail_id == RAIL_ID && (rail_meta == 0 || rail_meta == 1)) {
            return Err(DimensionsError::Unsupported);
        }

        if cart.hurt_timer > 0 {
            cart.hurt_timer -= 1;
        }
        if cart.damage > 0 {
            cart.damage -= 1;
        }
        cart.body.previous_position = cart.body.position;
        cart.body.motion[1] -= 0.039_999_999_105_930_33;

        if on_rail {
            let start_point = rail_point(grid, cart.body.position)?;
            cart.body.position[1] = f64::from(by);
            let (dir_x, dir_z) = if rail_meta == 1 {
                (2.0_f64, 0.0_f64)
            } else {
                (0.0_f64, 2.0_f64)
            };
            let length = (dir_x * dir_x + dir_z * dir_z).sqrt();
            let dot = cart.body.motion[0] * dir_x + cart.body.motion[2] * dir_z;
            let (dir_x, dir_z) = if dot < 0.0 {
                (-dir_x, -dir_z)
            } else {
                (dir_x, dir_z)
            };
            let speed = (cart.body.motion[0] * cart.body.motion[0]
                + cart.body.motion[2] * cart.body.motion[2])
                .sqrt();
            cart.body.motion[0] = speed * dir_x / length;
            cart.body.motion[2] = speed * dir_z / length;

            let endpoints = if rail_meta == 1 {
                ((-1, 0, 0), (1, 0, 0))
            } else {
                ((0, 0, -1), (0, 0, 1))
            };
            let world_point = |endpoint: (i32, i32, i32), axis: usize| {
                let base = match axis {
                    0 => f64::from(bx),
                    1 => f64::from(by),
                    _ => f64::from(bz),
                };
                base + 0.5 + f64::from([endpoint.0, endpoint.1, endpoint.2][axis]) * 0.5
            };
            let p0 = [
                world_point(endpoints.0, 0),
                world_point(endpoints.0, 1),
                world_point(endpoints.0, 2),
            ];
            let p1 = [
                world_point(endpoints.1, 0),
                world_point(endpoints.1, 1),
                world_point(endpoints.1, 2),
            ];
            let seg_x = p1[0] - p0[0];
            let seg_z = p1[2] - p0[2];
            let factor = if seg_x == 0.0 {
                cart.body.position[0] = f64::from(bx) + 0.5;
                cart.body.position[2] - f64::from(bz)
            } else {
                cart.body.position[2] = f64::from(bz) + 0.5;
                cart.body.position[0] - f64::from(bx)
            };
            cart.body.position[0] = p0[0] + seg_x * factor;
            cart.body.position[2] = p0[2] + seg_z * factor;
            let snapped_y = cart.body.position[1];
            cart.body.set_position_e(
                cart.body.position[0],
                snapped_y + f64::from(cart.body.eye_height),
                cart.body.position[2],
            );

            let mut move_x = cart.body.motion[0];
            let mut move_z = cart.body.motion[2];
            if cart.rider.is_some() {
                move_x *= 0.75;
                move_z *= 0.75;
            }
            let limit = 0.4_f64;
            move_x = move_x.clamp(-limit, limit);
            move_z = move_z.clamp(-limit, limit);
            move_body(grid, &mut cart.body, move_x, 0.0, move_z)?;

            if cart.rider.is_some() {
                cart.body.motion[0] *= 0.996_999_979_019_165;
                cart.body.motion[1] *= 0.0;
                cart.body.motion[2] *= 0.996_999_979_019_165;
            } else {
                cart.body.motion[0] *= 0.959_999_978_542_327_9;
                cart.body.motion[1] *= 0.0;
                cart.body.motion[2] *= 0.959_999_978_542_327_9;
            }

            let end_point = rail_point(grid, cart.body.position)?;
            if let (Some(end_point), Some(start)) = (end_point, start_point) {
                let adjust = (start[1] - end_point[1]) * 0.05;
                let current_speed = (cart.body.motion[0] * cart.body.motion[0]
                    + cart.body.motion[2] * cart.body.motion[2])
                    .sqrt();
                if current_speed > 0.0 {
                    cart.body.motion[0] =
                        (cart.body.motion[0] / current_speed) * (current_speed + adjust);
                    cart.body.motion[2] =
                        (cart.body.motion[2] / current_speed) * (current_speed + adjust);
                }
                let pos_x = cart.body.position[0];
                let pos_z = cart.body.position[2];
                cart.body.set_position_e(pos_x, end_point[1], pos_z);
            }

            let new_bx = floor_block(cart.body.position[0])?;
            let new_bz = floor_block(cart.body.position[2])?;
            if new_bx != bx || new_bz != bz {
                let current_speed = (cart.body.motion[0] * cart.body.motion[0]
                    + cart.body.motion[2] * cart.body.motion[2])
                    .sqrt();
                cart.body.motion[0] *= current_speed * f64::from(new_bx - bx);
                cart.body.motion[2] *= current_speed * f64::from(new_bz - bz);
            }
        } else {
            let limit = 0.4_f64;
            cart.body.motion[0] = cart.body.motion[0].clamp(-limit, limit);
            cart.body.motion[2] = cart.body.motion[2].clamp(-limit, limit);
            if cart.body.on_ground {
                cart.body.motion[0] *= 0.5;
                cart.body.motion[1] *= 0.5;
                cart.body.motion[2] *= 0.5;
            }
            let move_delta = cart.body.motion;
            move_body(
                grid,
                &mut cart.body,
                move_delta[0],
                move_delta[1],
                move_delta[2],
            )?;
            if !cart.body.on_ground {
                cart.body.motion[0] *= 0.949_999_988_079_071;
                cart.body.motion[1] *= 0.949_999_988_079_071;
                cart.body.motion[2] *= 0.949_999_988_079_071;
            }
        }
        minecart_yaw_update(cart);
        Ok(MinecartTickOutcome::default())
    }
}

// ---------------------------------------------------------------------------
// Weather multi-tick wrapper over the existing WeatherState::tick.
// ---------------------------------------------------------------------------

pub mod weather {
    use super::{DimensionsError, DimensionsResult};
    use crate::java_random::JavaRandom;
    use crate::weather::WeatherState;

    /// Run `ticks` consecutive native weather ticks on one RNG stream
    /// and return every post-tick snapshot plus the RNG after the
    /// sequence. The input state is not mutated on error.
    pub fn weather_sequence(
        initial: WeatherState,
        seed: i64,
        weather_enabled: bool,
        ticks: usize,
    ) -> DimensionsResult<(Vec<WeatherState>, JavaRandom)> {
        let intensities = [
            initial.previous_rain,
            initial.rain,
            initial.previous_thunder,
            initial.thunder,
        ];
        if intensities.iter().any(|value| !value.is_finite()) {
            return Err(DimensionsError::NonFiniteValue);
        }
        let mut state = initial;
        let mut rng = JavaRandom::new(seed);
        let mut snapshots = Vec::with_capacity(ticks);
        for _ in 0..ticks {
            state.tick(weather_enabled, &mut rng);
            snapshots.push(state);
        }
        Ok((snapshots, rng))
    }
}

// Re-export the most used entry points at the module root.
pub use portal::{
    IgniteOutcome, PortalContactEntity, PortalContactOutcome, PortalEvent, PortalOutcome,
    PortalWrite, ignite_with_flint, portal_contact, portal_neighbor_changed, remove_block,
    try_activate_portal,
};
pub use transport::{
    BoatDamageOutcome, BoatState, BoatTickOutcome, DropItem, MinecartState, MinecartTickOutcome,
    RiderState, TransportEvent, boat_damage, boat_in_water, boat_tick, minecart_tick,
};
pub use travel::{
    MakePortalOutcome, TravelEntity, TravelOutcome, find_portal, make_portal, provider_name,
    scale_travel, teleport_to_portal, travel_via_portal,
};
pub use weather::weather_sequence;
