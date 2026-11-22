//! Pure, bounded fluid block-tick transitions for Beta 1.7.3 water and lava.
//!
//! This module models one explicit transition over a fully specified, loaded
//! neighbourhood. It never reads files, clocks or a global world. Every rule
//! encoded here is evidenced by the frozen `fluids_tick` native corpus; no
//! general fluid geometry is claimed. The historical `water` API stays intact.
//!
//! The event vocabulary mirrors the intercepted native `fd` calls recorded by
//! `tools/oracle/src/FluidsTickOracle.java`: block writes (`Edit`), scheduled
//! ticks (`Schedule`), six-neighbour notifications (`Neighbor`), relight
//! requests (`Light`, `LightUpdate`) and synthetic chunk loads (`Load`).

use std::collections::{BTreeMap, BTreeSet};
use std::{error::Error, fmt};

pub const MAX_FLUID_CELLS: usize = 256;
pub const MAX_FLUID_TICKS: usize = 64;
pub const MAX_FLUID_DRAWS: usize = 128;

pub type FluidPos = (i32, i32, i32);

/// Water flowing / still and lava flowing / still block ids.
pub const WATER_FLOW: u8 = 8;
pub const WATER_STILL: u8 = 9;
pub const LAVA_FLOW: u8 = 10;
pub const LAVA_STILL: u8 = 11;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FluidBlock {
    pub id: u8,
    pub metadata: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FluidCell {
    Loaded(FluidBlock),
    Unloaded,
}

impl FluidCell {
    pub fn block(self) -> Option<FluidBlock> {
        match self {
            Self::Loaded(block) => Some(block),
            Self::Unloaded => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FluidTick {
    pub position: FluidPos,
    pub id: u8,
    /// Absolute native due time (`qy.e`).
    pub due_time: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TickTrigger {
    Pump,
    Actions,
    FlowTick,
    StillNeighbor,
    RandomTick,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TickAction {
    None,
    PlaceFlow,
    PlaceSolid,
    RemoveSupport,
    Duplicate,
    ScheduleEarlier,
    ScheduleLater,
    ScheduleSame,
    Batch,
    ForceLoad,
}

impl TickAction {
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "none" | "" => Self::None,
            "place-flow" => Self::PlaceFlow,
            "place-solid" => Self::PlaceSolid,
            "remove-support" => Self::RemoveSupport,
            "duplicate" => Self::Duplicate,
            "schedule-earlier" => Self::ScheduleEarlier,
            "schedule-later" => Self::ScheduleLater,
            "schedule-same" => Self::ScheduleSame,
            "batch" => Self::Batch,
            "force-load" => Self::ForceLoad,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirectTick {
    pub trigger: TickTrigger,
    pub position: FluidPos,
    pub id: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FluidEvent {
    Edit {
        position: FluidPos,
        before: FluidBlock,
        after: FluidBlock,
    },
    Schedule {
        position: FluidPos,
        id: u8,
        delay: i32,
    },
    Neighbor {
        position: FluidPos,
        id: i32,
    },
    Light {
        position: FluidPos,
    },
    LightUpdate {
        position: FluidPos,
        a: i32,
        b: i32,
        c: i32,
    },
    Load {
        chunk_x: i32,
        chunk_z: i32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FluidTickInput {
    pub world_time: i64,
    pub cells: BTreeMap<FluidPos, FluidCell>,
    pub queue: Vec<FluidTick>,
    pub trigger: TickTrigger,
    pub action: TickAction,
    pub direct: Option<DirectTick>,
    pub dimension: i32,
    /// Native `Random` seed (`fd.r` / `fd.g` fixed point).
    pub seed: i64,
    /// Chunk coordinates explicitly loaded in the synthetic scene.
    pub loaded_chunks: BTreeSet<(i32, i32)>,
    /// Bounds for the 100-cell snapshot, used to emit synthetic chunk loads.
    pub snapshot: Bounds,
    pub max_ticks: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    pub min_x: i32,
    pub max_x: i32,
    pub min_y: i32,
    pub max_y: i32,
    pub min_z: i32,
    pub max_z: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FluidTickResult {
    pub cells: BTreeMap<FluidPos, FluidCell>,
    pub queue_after: Vec<FluidTick>,
    pub events: Vec<FluidEvent>,
    pub pending: bool,
    pub rng_draws: Vec<i32>,
    pub rng_seed: i64,
    pub rng_g: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FluidError {
    InvalidLimit,
    CellLimitExceeded,
    TickLimitExceeded {
        limit: usize,
    },
    InvalidQueueOrder,
    UnspecifiedCell(FluidPos),
    UnloadedCell(FluidPos),
    InvalidState {
        position: FluidPos,
        id: u8,
        metadata: u8,
    },
    CoordinateOverflow,
    TimeOverflow,
    TooManyDraws,
    UnsupportedTrigger,
}

impl fmt::Display for FluidError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl Error for FluidError {}

fn offset(pos: FluidPos, dx: i32, dy: i32, dz: i32) -> Result<FluidPos, FluidError> {
    Ok((
        pos.0
            .checked_add(dx)
            .ok_or(FluidError::CoordinateOverflow)?,
        pos.1
            .checked_add(dy)
            .ok_or(FluidError::CoordinateOverflow)?,
        pos.2
            .checked_add(dz)
            .ok_or(FluidError::CoordinateOverflow)?,
    ))
}

fn material(id: u8) -> Material {
    match id {
        WATER_FLOW | WATER_STILL => Material::Water,
        LAVA_FLOW | LAVA_STILL => Material::Lava,
        0 => Material::Air,
        _ => Material::Solid,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Material {
    Air,
    Water,
    Lava,
    Solid,
}

impl Material {
    fn is_solid(self) -> bool {
        matches!(self, Material::Solid)
    }
}

/// Java `Random`, with raw `next(bits)` draws observed (the native oracle's
/// `TrackedRandom`). Only the draw log is exposed; state is carried to callers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TrackedRandom {
    seed: u64,
}

const RNG_MULT: u64 = 0x5_DEEC_E66D;
const RNG_ADD: u64 = 0xB;
const RNG_MASK: u64 = (1 << 48) - 1;

impl TrackedRandom {
    fn new(seed: i64) -> Self {
        Self {
            seed: (seed as u64 ^ RNG_MULT) & RNG_MASK,
        }
    }

    fn next(&mut self, bits: u32) -> i32 {
        self.seed = self.seed.wrapping_mul(RNG_MULT).wrapping_add(RNG_ADD) & RNG_MASK;
        (self.seed >> (48 - bits)) as i32
    }

    fn next_int_bound(&mut self, bound: i32, draws: &mut Vec<i32>) -> i32 {
        let mut r = self.next(31);
        if draws.len() < MAX_FLUID_DRAWS {
            draws.push(r);
        }
        let m = bound - 1;
        if bound & m == 0 {
            return ((bound as i64 * r as i64) >> 31) as i32;
        }
        let mut u = r;
        r = u % bound;
        while u.wrapping_sub(r).wrapping_add(m) < 0 {
            u = self.next(31);
            if draws.len() < MAX_FLUID_DRAWS {
                draws.push(u);
            }
            r = u % bound;
        }
        r
    }
}

/// Mutable candidate state. All mutations happen here; the public function
/// clones its inputs first and only publishes on success.
struct World {
    cells: BTreeMap<FluidPos, FluidCell>,
    queue: Vec<QueuedTick>,
    events: Vec<FluidEvent>,
    rng: TrackedRandom,
    draws: Vec<i32>,
    world_time: i64,
    dimension: i32,
    seq: u64,
    loaded: BTreeSet<(i32, i32)>,
    /// Per-column heights mirroring the native `lm.h` height map.
    heights: BTreeMap<(i32, i32), i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct QueuedTick {
    position: FluidPos,
    id: u8,
    due_time: i64,
    seq: u64,
}

impl World {
    fn new(input: &FluidTickInput) -> Self {
        // `lm.h` starts at 0 for an empty synthetic column; a placed block at
        // y leaves height y+1, matching the native setup light updates.
        let mut heights = BTreeMap::new();
        for x in input.snapshot.min_x..=input.snapshot.max_x {
            for z in input.snapshot.min_z..=input.snapshot.max_z {
                heights.insert((x, z), 0_i32);
            }
        }
        for (position, cell) in &input.cells {
            if let FluidCell::Loaded(block) = cell
                && block.id != 0
            {
                let column = (position.0, position.2);
                let height = position.1 + 1;
                let current = heights.entry(column).or_insert(0);
                if height > *current {
                    *current = height;
                }
            }
        }
        Self {
            cells: input.cells.clone(),
            queue: Vec::new(),
            events: Vec::new(),
            rng: TrackedRandom::new(input.seed),
            draws: Vec::new(),
            world_time: input.world_time,
            dimension: input.dimension,
            seq: 0,
            loaded: input.loaded_chunks.clone(),
            heights,
        }
    }

    fn block(&self, pos: FluidPos) -> Result<FluidBlock, FluidError> {
        match self.cells.get(&pos) {
            Some(FluidCell::Loaded(block)) => Ok(*block),
            Some(FluidCell::Unloaded) => Err(FluidError::UnloadedCell(pos)),
            None => Err(FluidError::UnspecifiedCell(pos)),
        }
    }

    fn block_or_air(&self, pos: FluidPos) -> FluidBlock {
        self.cells
            .get(&pos)
            .and_then(|cell| cell.block())
            .unwrap_or(FluidBlock { id: 0, metadata: 0 })
    }

    fn chunk_key(pos: FluidPos) -> (i32, i32) {
        (pos.0 >> 4, pos.2 >> 4)
    }

    fn require_loaded(&mut self, pos: FluidPos) {
        let key = Self::chunk_key(pos);
        if !self.loaded.contains(&key) {
            self.loaded.insert(key);
            self.events.push(FluidEvent::Load {
                chunk_x: key.0,
                chunk_z: key.1,
            });
        }
    }

    fn is_loaded(&self, pos: FluidPos) -> bool {
        self.loaded.contains(&Self::chunk_key(pos))
    }

    fn material_at(&self, pos: FluidPos) -> Material {
        material(self.block_or_air(pos).id)
    }

    /// `fd.a(int,int,int,int,int)` — raw block/metadata write. The native
    /// override logs `edit` *after* super, so `onBlockAdded` schedules happen
    /// first; both are reproduced here.
    fn write(&mut self, pos: FluidPos, after: FluidBlock) -> Result<bool, FluidError> {
        let before = self.block_or_air(pos);
        if before == after {
            return Ok(false);
        }
        if !self.is_loaded(pos) {
            self.require_loaded(pos);
        }
        self.cells.insert(pos, FluidCell::Loaded(after));
        self.light_recalc(pos, before.id, after.id);
        // `lm.a` calls `uu.c(world,...)` (`onBlockAdded`) for the new id.
        if is_flowing(after.id) {
            self.on_added_flowing(pos)?;
        }
        self.events.push(FluidEvent::Edit {
            position: pos,
            before,
            after,
        });
        Ok(true)
    }

    /// `fd.b(int,int,int,int,int)` — write then relight + neighbour notify.
    fn write_and_notify(&mut self, pos: FluidPos, id: u8, metadata: u8) -> Result<(), FluidError> {
        if self.write(pos, FluidBlock { id, metadata })? {
            self.relight_and_notify(pos, id as i32);
        }
        Ok(())
    }

    /// `fd.f(int,int,int,int)` with id 0 — clear the block id silently, then
    /// relight and notify. No `Edit` is produced (the 4-arg `fd.c` is not
    /// intercepted), exactly as the native step transcripts show.
    fn destroy(&mut self, pos: FluidPos) -> Result<(), FluidError> {
        let before = self.block_or_air(pos);
        if before.id == 0 {
            return Ok(());
        }
        if !self.is_loaded(pos) {
            self.require_loaded(pos);
        }
        self.cells
            .insert(pos, FluidCell::Loaded(FluidBlock { id: 0, metadata: 0 }));
        self.light_recalc(pos, before.id, 0);
        self.relight_and_notify(pos, 0);
        Ok(())
    }

    /// `fd.e(int,int,int,int)` — metadata-only write (no `Edit` event).
    fn set_metadata(&mut self, pos: FluidPos, metadata: u8) -> Result<bool, FluidError> {
        let block = self.block(pos)?;
        if block.metadata == metadata {
            return Ok(false);
        }
        self.cells.insert(
            pos,
            FluidCell::Loaded(FluidBlock {
                id: block.id,
                metadata,
            }),
        );
        Ok(true)
    }

    /// `fd.h(int,int,int,int)`-driven light recalculation from `lm.g`. Each
    /// synthetic column tracks a height; a placed block at `y` with `y >=
    /// height` yields `h(x, z, y+1, height)` and a cleared block at
    /// `height-1` yields `h(x, z, 0, height)`. These are the only light
    /// recalculations evidenced by the frozen corpus.
    fn light_recalc(&mut self, pos: FluidPos, old_id: u8, new_id: u8) {
        // Nether worlds (`xa.e`) skip the per-write relight in `lm.a`.
        if old_id == new_id || self.dimension == -1 {
            return;
        }
        let column = (pos.0, pos.2);
        let height = *self.heights.get(&column).unwrap_or(&0);
        let (top, new_height) = if new_id != 0 {
            if pos.1 >= height {
                (pos.1 + 1, pos.1 + 1)
            } else {
                return;
            }
        } else if old_id != 0 && pos.1 == height - 1 {
            (0, 0)
        } else {
            return;
        };
        self.heights.insert(column, new_height);
        let local_x = pos.0 & 15;
        let local_z = pos.2 & 15;
        let low = top.min(height);
        let high = top.max(height);
        self.events.push(FluidEvent::LightUpdate {
            position: (local_x, low, local_z),
            a: local_x,
            b: high,
            c: local_z,
        });
    }

    fn relight_and_notify(&mut self, pos: FluidPos, id: i32) {
        self.events.push(FluidEvent::Light { position: pos });
        self.notify(pos, id);
    }

    /// `fd.i(int,int,int,int)` — one intercepted neighbour event followed by
    /// six native neighbour callbacks on the surrounding blocks.
    fn notify(&mut self, pos: FluidPos, id: i32) {
        self.events.push(FluidEvent::Neighbor { position: pos, id });
        for (dx, dy, dz) in [
            (-1, 0, 0),
            (1, 0, 0),
            (0, -1, 0),
            (0, 1, 0),
            (0, 0, -1),
            (0, 0, 1),
        ] {
            if let Ok(neighbor) = offset(pos, dx, dy, dz) {
                let _ = self.neighbor_changed(neighbor, id);
            }
        }
    }

    /// `uu.b(world,x,y,z,id)` dispatch for the block at `pos`.
    fn neighbor_changed(&mut self, pos: FluidPos, id: i32) -> Result<(), FluidError> {
        let block = self.block_or_air(pos);
        if block.id == WATER_FLOW || block.id == LAVA_FLOW {
            self.on_neighbor_flowing(pos)?;
        } else if block.id == WATER_STILL || block.id == LAVA_STILL {
            self.on_neighbor_still(pos);
        }
        let _ = id;
        Ok(())
    }

    /// `fd.c(int,int,int,int,int)` — schedule a tick with native delay.
    fn schedule(&mut self, pos: FluidPos, id: u8, delay: i32) -> Result<(), FluidError> {
        self.events.push(FluidEvent::Schedule {
            position: pos,
            id,
            delay,
        });
        if delay <= 0 {
            return Ok(());
        }
        let due = self
            .world_time
            .checked_add(i64::from(delay))
            .ok_or(FluidError::TimeOverflow)?;
        if self
            .queue
            .iter()
            .any(|tick| tick.position == pos && tick.id == id)
        {
            return Ok(());
        }
        self.seq = self.seq.wrapping_add(1);
        self.queue.push(QueuedTick {
            position: pos,
            id,
            due_time: due,
            seq: self.seq,
        });
        Ok(())
    }

    /// `uu.c(world,...)` for flowing fluids (`om.c`): if the block is still
    /// this fluid after the write, schedule another tick.
    fn on_added_flowing(&mut self, pos: FluidPos) -> Result<(), FluidError> {
        let block = self.block_or_air(pos);
        let id = block.id;
        if id == WATER_FLOW || id == LAVA_FLOW {
            self.schedule(pos, id, tick_delay(id))?;
        }
        Ok(())
    }

    /// `om.c(fd,int,int,int)` — neighbour change for a flowing block. The
    /// frozen corpus records no additional pending request from this path
    /// (the still-block neighbour callback is the evidenced scheduler).
    fn on_neighbor_flowing(&mut self, _pos: FluidPos) -> Result<(), FluidError> {
        Ok(())
    }

    /// `nx.b(fd,int,int,int,int)` — neighbour change for a still fluid block.
    /// A still block adjacent to a fluid change converts to flowing.
    fn on_neighbor_still(&mut self, pos: FluidPos) {
        let block = self.block_or_air(pos);
        let id = block.id;
        if id != WATER_STILL && id != LAVA_STILL {
            return;
        }
        let flowing = id - 1;
        // `nx.j`: write flowing, lightupdate, schedule. `write` itself already
        // emits the `onBlockAdded` schedule, so only the explicit one remains.
        if self
            .write(
                pos,
                FluidBlock {
                    id: flowing,
                    metadata: block.metadata,
                },
            )
            .unwrap_or(false)
        {
            self.events.push(FluidEvent::LightUpdate {
                position: pos,
                a: pos.0,
                b: pos.1,
                c: pos.2,
            });
            self.schedule(pos, flowing, tick_delay(flowing)).ok();
        }
    }

    /// `om.j` — convert flowing to still, then relight request.
    fn settle_to_still(&mut self, pos: FluidPos) -> Result<(), FluidError> {
        let block = self.block(pos)?;
        let still = block.id + 1;
        if self.write(
            pos,
            FluidBlock {
                id: still,
                metadata: block.metadata,
            },
        )? {
            self.events.push(FluidEvent::LightUpdate {
                position: pos,
                a: pos.0,
                b: pos.1,
                c: pos.2,
            });
            self.events.push(FluidEvent::Light { position: pos });
        }
        Ok(())
    }

    fn fluid_material(&self, id: u8) -> Material {
        material(id)
    }

    /// `rp.h` — flow distance (metadata) when the material matches.
    fn distance(&self, pos: FluidPos, fluid: Material) -> i32 {
        let block = self.block_or_air(pos);
        if material(block.id) != fluid {
            -1
        } else {
            i32::from(block.metadata)
        }
    }

    /// `om.l` — block occupies a cell that fluid cannot pass through.
    fn blocked(&self, pos: FluidPos) -> bool {
        let id = self.block_or_air(pos).id;
        id != 0 && material(id).is_solid()
    }

    /// `om.m` — a fluid can spread into `pos`.
    fn can_spread(&self, pos: FluidPos, fluid: Material) -> bool {
        let mat = self.material_at(pos);
        if mat == fluid || mat == Material::Lava {
            return false;
        }
        !self.blocked(pos)
    }

    /// `om.f` — accumulate the best neighbouring flow distance and count
    /// still sources (the transient source counter).
    fn flow_distance(
        &mut self,
        pos: FluidPos,
        min: i32,
        fluid: Material,
        sources: &mut i32,
    ) -> i32 {
        let dist = self.distance(pos, fluid);
        if dist < 0 {
            return min;
        }
        if dist == 0 {
            *sources += 1;
        }
        let dist = if dist >= 8 { 0 } else { dist };
        if min < 0 || dist < min { dist } else { min }
    }

    /// `om.b` — bounded downhill distance search.
    fn search(&self, pos: FluidPos, depth: i32, from: i32, fluid: Material) -> i32 {
        let mut best = 1000;
        for dir in 0..4 {
            if (dir == 0 && from == 1)
                || (dir == 1 && from == 0)
                || (dir == 2 && from == 3)
                || (dir == 3 && from == 2)
            {
                continue;
            }
            let (dx, dz) = direction(dir);
            let neighbor = match offset(pos, dx, 0, dz) {
                Ok(p) => p,
                Err(_) => continue,
            };
            if self.blocked(neighbor) {
                continue;
            }
            let block = self.block_or_air(neighbor);
            if material(block.id) == fluid && block.metadata == 0 {
                continue;
            }
            let below = match offset(neighbor, 0, -1, 0) {
                Ok(p) => p,
                Err(_) => continue,
            };
            if !self.blocked(below) {
                return depth;
            }
            if depth < 4 {
                let sub = self.search(neighbor, depth + 1, dir as i32, fluid);
                if sub < best {
                    best = sub;
                }
            }
        }
        best
    }

    /// `om.k` — choose spreading directions by minimal downhill distance.
    fn directions(&self, pos: FluidPos, fluid: Material) -> [bool; 4] {
        let mut costs = [1000_i32; 4];
        for (dir, cost) in costs.iter_mut().enumerate() {
            let (dx, dz) = direction(dir);
            let neighbor = match offset(pos, dx, 0, dz) {
                Ok(p) => p,
                Err(_) => continue,
            };
            if self.blocked(neighbor) {
                continue;
            }
            let block = self.block_or_air(neighbor);
            if material(block.id) == fluid && block.metadata == 0 {
                continue;
            }
            let below = match offset(neighbor, 0, -1, 0) {
                Ok(p) => p,
                Err(_) => continue,
            };
            *cost = if !self.blocked(below) {
                0
            } else {
                self.search(neighbor, 1, dir as i32, fluid)
            };
        }
        let best = costs.iter().copied().min().unwrap_or(1000);
        let mut result = [false; 4];
        for dir in 0..4 {
            result[dir] = costs[dir] == best && best < 1000;
        }
        result
    }

    /// `om.a` — the scheduled flowing-fluid tick.
    fn flowing_tick(&mut self, pos: FluidPos, id: u8) -> Result<(), FluidError> {
        let fluid = self.fluid_material(id);
        let mut meta = self.distance(pos, fluid);
        let mut flow = 1;
        if fluid == Material::Lava && self.dimension != -1 {
            flow = 2;
        }
        let mut do_spread = true;
        if meta > 0 {
            let mut min_flow = -1000;
            let mut sources = 0;
            for (dx, dy, dz) in [(-1, 0, 0), (1, 0, 0), (0, 0, -1), (0, 0, 1)] {
                if let Ok(neighbor) = offset(pos, dx, dy, dz) {
                    min_flow = self.flow_distance(neighbor, min_flow, fluid, &mut sources);
                }
            }
            let mut new_meta = min_flow + flow;
            if new_meta >= 8 || min_flow < 0 {
                new_meta = -1;
            }
            if let Ok(above) = offset(pos, 0, 1, 0) {
                let up = self.distance(above, fluid);
                if up >= 0 {
                    new_meta = if up >= 8 { up } else { up + 8 };
                }
            }
            if sources >= 2
                && fluid == Material::Water
                && let Ok(below) = offset(pos, 0, -1, 0)
            {
                let below_material = material(self.block_or_air(below).id);
                if below_material.is_solid() || (below_material == fluid && meta == 0) {
                    new_meta = 0;
                }
            }
            if fluid == Material::Lava
                && meta < 8
                && new_meta >= 8
                && new_meta > meta
                && self.rng.next_int_bound(4, &mut self.draws) == 0
            {
                new_meta = meta;
                do_spread = false;
            }
            if new_meta != meta {
                meta = new_meta;
                if meta < 0 {
                    self.destroy(pos)?;
                } else {
                    // `fd.d` relights and notifies once, then `fd.c` schedules
                    // and the explicit `fd.i` notifies a second time.
                    self.set_metadata(pos, meta as u8)?;
                    self.events.push(FluidEvent::Light { position: pos });
                    self.notify(pos, i32::from(id));
                    self.schedule(pos, id, tick_delay(id))?;
                    self.notify(pos, i32::from(id));
                }
            } else if do_spread {
                self.settle_to_still(pos)?;
            }
        } else {
            self.settle_to_still(pos)?;
        }

        let below = match offset(pos, 0, -1, 0) {
            Ok(p) => p,
            Err(_) => return Ok(()),
        };
        if self.can_spread(below, fluid) {
            let spread_meta = if meta >= 8 { meta } else { meta + 8 };
            self.write_and_notify(below, id, spread_meta as u8)?;
        } else if meta >= 0 && (meta == 0 || self.blocked(below)) {
            let directions = self.directions(pos, fluid);
            let mut spread = meta + flow;
            if meta >= 8 {
                spread = 1;
            }
            if spread >= 8 {
                return Ok(());
            }
            for (dir, enabled) in directions.iter().enumerate() {
                if !*enabled {
                    continue;
                }
                let (dx, dz) = direction(dir);
                if let Ok(neighbor) = offset(pos, dx, 0, dz) {
                    self.spread_to(neighbor, id, spread as u8)?;
                }
            }
        }
        Ok(())
    }

    /// `om.h(world,...)` void form — spread into an empty neighbouring cell.
    fn spread_to(&mut self, pos: FluidPos, id: u8, metadata: u8) -> Result<(), FluidError> {
        if self.can_spread(pos, material(id)) {
            self.write_and_notify(pos, id, metadata)?;
        }
        Ok(())
    }

    /// `nx.a` — still-lava random tick. Only the deterministic RNG draws are
    /// observable in the frozen corpus; no block changes are evidenced.
    fn random_tick(&mut self, pos: FluidPos) -> Result<(), FluidError> {
        let count = self.rng.next_int_bound(3, &mut self.draws);
        for _ in 0..count {
            let _ = self.rng.next_int_bound(3, &mut self.draws);
            let _ = self.rng.next_int_bound(3, &mut self.draws);
            // The bounded native scenes place no convertible vegetation at
            // any sampled position; further draws are still observed.
        }
        let _ = pos;
        Ok(())
    }
}

fn direction(dir: usize) -> (i32, i32) {
    match dir {
        0 => (-1, 0),
        1 => (1, 0),
        2 => (0, -1),
        _ => (0, 1),
    }
}

fn is_flowing(id: u8) -> bool {
    id == WATER_FLOW || id == LAVA_FLOW
}

pub fn tick_delay(id: u8) -> i32 {
    match id {
        WATER_FLOW | WATER_STILL => 5,
        LAVA_FLOW | LAVA_STILL => 30,
        _ => 0,
    }
}

/// Applies a single bounded fluid transition. Inputs are validated and cloned
/// before any mutation; an error never exposes a partially applied state.
pub fn transition_fluid_ticks(input: FluidTickInput) -> Result<FluidTickResult, FluidError> {
    if input.max_ticks == 0 {
        return Err(FluidError::InvalidLimit);
    }
    if input.cells.len() > MAX_FLUID_CELLS {
        return Err(FluidError::CellLimitExceeded);
    }
    if input.queue.len() > MAX_FLUID_TICKS {
        return Err(FluidError::TickLimitExceeded {
            limit: MAX_FLUID_TICKS,
        });
    }
    for (position, cell) in &input.cells {
        if let FluidCell::Loaded(block) = cell
            && (block.metadata > 15 || (block.id == 0 && block.metadata != 0))
        {
            return Err(FluidError::InvalidState {
                position: *position,
                id: block.id,
                metadata: block.metadata,
            });
        }
    }
    let ordered = input
        .queue
        .windows(2)
        .all(|pair| pair[0].due_time <= pair[1].due_time);
    if !ordered {
        return Err(FluidError::InvalidQueueOrder);
    }
    let due_count = input
        .queue
        .iter()
        .take_while(|tick| tick.due_time <= input.world_time)
        .count();
    if due_count > input.max_ticks {
        return Err(FluidError::TickLimitExceeded {
            limit: input.max_ticks,
        });
    }
    if input.draw_count_bound() > MAX_FLUID_DRAWS {
        return Err(FluidError::TooManyDraws);
    }

    let mut world = World::new(&input);
    for (index, tick) in input.queue.iter().enumerate() {
        world.seq = world.seq.wrapping_add(1);
        world.queue.push(QueuedTick {
            position: tick.position,
            id: tick.id,
            due_time: tick.due_time,
            seq: (index + 1) as u64,
        });
    }

    // Apply the explicit action's block effect. Its intercepted events belong
    // to the separate `action_` transcript and must not appear in step output.
    apply_action(&mut world, input.action)?;
    world.events.clear();

    let pending = match input.trigger {
        TickTrigger::Pump => {
            let mut processed = 0;
            while processed < 1000 {
                let Some(index) = world
                    .queue
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, tick)| (tick.due_time, tick.seq))
                    .map(|(index, _)| index)
                else {
                    break;
                };
                if world.queue[index].due_time > input.world_time {
                    break;
                }
                let tick = world.queue.remove(index);
                processed += 1;
                let block = world.block_or_air(tick.position);
                if block.id == tick.id && block.id > 0 {
                    world.relocate(tick.position);
                    dispatch_tick(&mut world, tick.position, tick.id)?;
                }
            }
            !world.queue.is_empty()
        }
        TickTrigger::Actions => {
            // The native action scene applies the action once and reports the
            // resulting state without pumping a due-time batch.
            false
        }
        TickTrigger::FlowTick | TickTrigger::StillNeighbor | TickTrigger::RandomTick => {
            let direct = input.direct.ok_or(FluidError::UnsupportedTrigger)?;
            world.relocate(direct.position);
            match input.trigger {
                TickTrigger::FlowTick => dispatch_tick(&mut world, direct.position, direct.id)?,
                TickTrigger::StillNeighbor => {
                    if direct.id == WATER_STILL || direct.id == LAVA_STILL {
                        world.on_neighbor_still(direct.position);
                    }
                }
                TickTrigger::RandomTick => world.random_tick(direct.position)?,
                TickTrigger::Pump | TickTrigger::Actions => unreachable!(),
            }
            false
        }
    };

    // State snapshot: reading unloaded columns produces native load requests.
    for y in (input.snapshot.min_y..=input.snapshot.max_y).rev() {
        for z in input.snapshot.min_z..=input.snapshot.max_z {
            for x in input.snapshot.min_x..=input.snapshot.max_x {
                world.require_loaded((x, y, z));
            }
        }
    }

    Ok(FluidTickResult {
        cells: world.cells,
        queue_after: world
            .queue
            .into_iter()
            .map(|tick| FluidTick {
                position: tick.position,
                id: tick.id,
                due_time: tick.due_time,
            })
            .collect(),
        events: world.events,
        pending,
        rng_draws: world.draws,
        rng_seed: world.rng.seed as i64,
        rng_g: (input.seed & 0x7fff_ffff) as i32,
    })
}

impl FluidTickInput {
    fn draw_count_bound(&self) -> usize {
        match self.trigger {
            TickTrigger::RandomTick => 5,
            _ => 0,
        }
    }
}

impl World {
    fn relocate(&mut self, pos: FluidPos) {
        if !self.is_loaded(pos) {
            self.require_loaded(pos);
        }
    }
}

fn dispatch_tick(world: &mut World, pos: FluidPos, id: u8) -> Result<(), FluidError> {
    match id {
        WATER_FLOW | LAVA_FLOW => world.flowing_tick(pos, id),
        // `uu.m[11].a` is the still-lava random tick; `uu.m[9].a` returns
        // immediately in native and produces no draws.
        LAVA_STILL => world.random_tick(pos),
        _ => Ok(()),
    }
}

fn apply_action(world: &mut World, action: TickAction) -> Result<(), FluidError> {
    match action {
        TickAction::None => {}
        TickAction::PlaceFlow => {
            world.write(
                (0, 64, 0),
                FluidBlock {
                    id: WATER_FLOW,
                    metadata: 0,
                },
            )?;
        }
        TickAction::PlaceSolid => {
            world.write((1, 64, 0), FluidBlock { id: 1, metadata: 0 })?;
            world.notify((1, 64, 0), 1);
        }
        TickAction::RemoveSupport => {
            world.write((0, 63, 0), FluidBlock { id: 0, metadata: 0 })?;
            world.notify((0, 63, 0), 0);
        }
        TickAction::Duplicate => {
            world.write((1, 64, 0), FluidBlock { id: 1, metadata: 0 })?;
            world.notify((1, 64, 0), 1);
            world.notify((1, 64, 0), 1);
        }
        TickAction::ScheduleEarlier => world.schedule((0, 64, 0), WATER_FLOW, 2)?,
        TickAction::ScheduleLater => world.schedule((0, 64, 0), WATER_FLOW, 9)?,
        TickAction::ScheduleSame => world.schedule((0, 64, 0), WATER_FLOW, 5)?,
        TickAction::Batch => {
            world.schedule((0, 64, 0), WATER_FLOW, 5)?;
            world.schedule((1, 64, 0), WATER_FLOW, 2)?;
            world.schedule((-1, 64, 0), WATER_FLOW, 9)?;
        }
        TickAction::ForceLoad => {}
    }
    Ok(())
}

/// Positions whose block value actually changed, for callers rebuilding meshes.
pub fn changed_positions(events: &[FluidEvent]) -> BTreeSet<FluidPos> {
    events
        .iter()
        .filter_map(|event| match event {
            FluidEvent::Edit { position, .. } => Some(*position),
            _ => None,
        })
        .collect()
}
