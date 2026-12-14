//! Viewer-side redstone runtime (REDSTONE-001-A03).
//!
//! A separate accepted-core [`CoreRuntime`] over a
//! [`BlockSceneAdapter`], with its own `TickQueue` and its own
//! `world_time` inside the core runtime. It is pumped every 50 ms from
//! the viewer main loop.
//!
//! Tick order in the viewer frame (documented at the call site in
//! `main.rs`): the untouched fluid steps run first, then this redstone
//! pump, then the unified `tick_world` grass/random pass. The three
//! queues stay separate by design (REDSTONE-001 limits: no
//! fluid/sand/fire/entity intersections in one shared viewer queue).
//!
//! The adapter works on a clone of the published `BlockScene`. Every
//! operation is a transaction: id/meta writes land only in the clone
//! and are published by the caller through the existing
//! dirty-chunk/mesh path (see `publish_redstone_outcome` in `main.rs`,
//! which relights cells whose id changed — in particular redstone
//! torch 75<->76 toggles, emission 7 vs 0). On failure the clone is
//! discarded, no dirty chunks are reported, and the runtime is rebuilt
//! from the pre-transaction snapshot (queue entries with their due
//! times, world time, scene, piston tiles and dispenser items). The
//! core runtime exposes no way to restore its torch burnout list or
//! tracked-RNG sequence into a rebuilt instance, so that one recovery
//! path reseeds the tracked random and starts with an empty burnout
//! list; successful operations never take that path.
//!
//! Pressure plates: the core asks `entity_present` per plate kind.
//! The viewer supplies exactly one entity query — the player:
//! for the wooden plate (native `b(null)`, any entity) the token is
//! the player AABB intersecting the plate box. The stone plate asks
//! for mobs (`a(ls)`); the player never triggers it (native
//! `plate-stone-player-rejected`) and mob/any queries are unavailable
//! in the viewer, so stone plates stay unpressed here. That is an
//! honest viewer limitation, not a silent `none` token claim.
//!
//! No redstone block placement is added here or in
//! `placement_runtime`: circuits in the viewer come from the loaded
//! world; the player can only click and power them.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::time::Duration;

use beta_core::block::BlockScene;
use beta_core::chunk::{BlockData, split_block_coord};
use beta_core::geometry::Aabb;
use beta_core::redstone::{
    ItemStackCore, PistonTile, PlateKind, RedstoneError, RedstoneEvent,
    RedstoneRuntime as CoreRuntime, RedstoneWorld, SpawnRecord,
};
use beta_core::tick_queue::{QueueSnapshot, ScheduledTick, TickQueue};

/// Fixed 50 ms redstone step, matching the viewer's other 20 Hz loops.
pub const REDSTONE_TICK: Duration = Duration::from_millis(50);

/// Block-cell position in world coordinates.
pub type Position = (i32, i32, i32);

/// Wooden pressure plate id (`bv` with the `b(null)` any-entity query).
pub const PLATE_WOOD_ID: u8 = 72;
/// Stone pressure plate id (`bv` with the `a(ls)` mob query).
pub const PLATE_STONE_ID: u8 = 70;

/// Errors of the viewer redstone transaction layer. Adapter failures
/// arrive as strings from the `BlockScene` clone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewerRedstoneError {
    Core(RedstoneError<String>),
}

impl fmt::Display for ViewerRedstoneError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Core(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for ViewerRedstoneError {}

impl From<RedstoneError<String>> for ViewerRedstoneError {
    fn from(error: RedstoneError<String>) -> Self {
        Self::Core(error)
    }
}

pub type ViewerRedstoneResult<T> = Result<T, ViewerRedstoneError>;

/// One recorded `record_sound` side effect of the adapter.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedSound {
    pub name: String,
    pub volume: f32,
    pub pitch_bits: u32,
    pub position: (f64, f64, f64),
}

/// One recorded `record_fx` side effect of the adapter.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedFx {
    pub name: String,
    pub args: [f64; 6],
}

/// Published result of one successful redstone transaction. `scene` is
/// the adapter's working clone after the operation; the caller
/// publishes `changed` cells through the dirty/mesh path and relights
/// id-changed cells (torch 75<->76 included).
#[derive(Debug, Clone)]
pub struct RedstoneOutcome {
    pub scene: BlockScene,
    pub changed: Vec<Position>,
    pub events: Vec<RedstoneEvent>,
    pub spawns: Vec<SpawnRecord>,
    pub sounds: Vec<RecordedSound>,
    pub fx: Vec<RecordedFx>,
    pub area_updates: usize,
    /// `uu.a(fd,III,gs)` result for click transactions.
    pub handled: bool,
    /// Core pump counters for tick transactions.
    pub pump_processed: usize,
    pub pump_remaining: bool,
    pub world_time: i64,
}

/// The native pressure-plate box `bv.h` queries:
/// `(x+0.125, y, z+0.125)` to `(x+1-0.125, y+0.25, z+1-0.125)`,
/// computed in the same f32 arithmetic as the core.
#[must_use]
pub fn plate_box(x: i32, y: i32, z: i32) -> Aabb {
    let eighth = 0.125_f32;
    Aabb::new(
        [
            f64::from((x as f32) + eighth),
            f64::from(y),
            f64::from((z as f32) + eighth),
        ],
        [
            f64::from(((x.wrapping_add(1)) as f32) - eighth),
            f64::from(y) + 0.25,
            f64::from(((z.wrapping_add(1)) as f32) - eighth),
        ],
    )
}

fn unloaded(x: i32, y: i32, z: i32) -> String {
    format!("redstone world read unloaded cell ({x},{y},{z})")
}

/// Adapter from a working clone of the disposable viewer `BlockScene`
/// to the accepted core [`RedstoneWorld`]. Reads outside build height
/// behave like native `fd.a` (air when the chunk is loaded); writes
/// outside the loaded scene are errors, never implicit air. Changed
/// cells are recorded for one batch publication.
#[derive(Debug, Clone)]
pub struct BlockSceneAdapter {
    scene: BlockScene,
    /// `(id, metadata)` states that have a viewer mapping at all.
    mapped_states: BTreeSet<(u8, u8)>,
    /// `(id, metadata)` states whose mapping is a full cube.
    full_cube_states: BTreeSet<(u8, u8)>,
    player_aabb: Option<Aabb>,
    piston_tiles: BTreeMap<Position, PistonTile>,
    dispenser_items: BTreeMap<Position, [Option<ItemStackCore>; 9]>,
    changed: BTreeSet<Position>,
    spawns: Vec<SpawnRecord>,
    sounds: Vec<RecordedSound>,
    fx: Vec<RecordedFx>,
    area_updates: usize,
    writes: usize,
    /// Test/fault injection: fail the Nth write of a transaction
    /// (1-based) before applying it.
    fail_after_writes: Option<usize>,
}

impl BlockSceneAdapter {
    #[must_use]
    pub fn new(scene: BlockScene) -> Self {
        Self {
            scene,
            mapped_states: BTreeSet::new(),
            full_cube_states: BTreeSet::new(),
            player_aabb: None,
            piston_tiles: BTreeMap::new(),
            dispenser_items: BTreeMap::new(),
            changed: BTreeSet::new(),
            spawns: Vec::new(),
            sounds: Vec::new(),
            fx: Vec::new(),
            area_updates: 0,
            writes: 0,
            fail_after_writes: None,
        }
    }

    #[must_use]
    pub fn with_normal_cubes(
        scene: BlockScene,
        mapped_states: BTreeSet<(u8, u8)>,
        full_cube_states: BTreeSet<(u8, u8)>,
    ) -> Self {
        Self {
            mapped_states,
            full_cube_states,
            ..Self::new(scene)
        }
    }

    #[must_use]
    pub const fn scene(&self) -> &BlockScene {
        &self.scene
    }

    fn loaded_chunk(&self, chunk_x: i32, chunk_z: i32) -> bool {
        let (Some(x), Some(z)) = (chunk_x.checked_mul(16), chunk_z.checked_mul(16)) else {
            return false;
        };
        matches!(self.scene.block(x, 64, z), Ok(Some(_)))
    }

    /// Native read path: outside `0..128` height the cell reads as air
    /// when its chunk is loaded; an unloaded chunk is an error.
    fn read_cell(&self, x: i32, y: i32, z: i32) -> Result<BlockData, String> {
        if !(0..128).contains(&y) {
            let (chunk_x, _) = split_block_coord(x);
            let (chunk_z, _) = split_block_coord(z);
            if !self.loaded_chunk(chunk_x, chunk_z) {
                return Err(unloaded(x, y, z));
            }
            return Ok(BlockData::default());
        }
        self.scene
            .block(x, y, z)
            .map_err(|error| error.to_string())?
            .ok_or_else(|| unloaded(x, y, z))
    }

    fn write_cell(&mut self, position: Position, value: BlockData) -> Result<(), String> {
        self.writes += 1;
        if self.fail_after_writes == Some(self.writes) {
            return Err(format!("injected redstone write failure at {position:?}"));
        }
        match self
            .scene
            .apply_block_states(&[(position, value)])
            .map_err(|error| error.to_string())?
        {
            Some(_) => {
                self.changed.insert(position);
                Ok(())
            }
            None => Ok(()),
        }
    }

    fn write_id(&mut self, x: i32, y: i32, z: i32, id: u8) -> Result<(), String> {
        let mut value = self
            .scene
            .block(x, y, z)
            .map_err(|error| error.to_string())?
            .ok_or_else(|| unloaded(x, y, z))?;
        if value.id == id {
            return Ok(());
        }
        value.id = id;
        self.write_cell((x, y, z), value)
    }

    fn write_meta(&mut self, x: i32, y: i32, z: i32, meta: u8) -> Result<(), String> {
        let mut value = self
            .scene
            .block(x, y, z)
            .map_err(|error| error.to_string())?
            .ok_or_else(|| unloaded(x, y, z))?;
        if value.metadata == meta {
            return Ok(());
        }
        value.metadata = meta;
        self.write_cell((x, y, z), value)
    }
}

impl RedstoneWorld for BlockSceneAdapter {
    type Error = String;

    fn block_id(&self, x: i32, y: i32, z: i32) -> Result<u8, String> {
        Ok(self.read_cell(x, y, z)?.id)
    }

    fn block_meta(&self, x: i32, y: i32, z: i32) -> Result<u8, String> {
        Ok(self.read_cell(x, y, z)?.metadata)
    }

    fn write_id(&mut self, x: i32, y: i32, z: i32, id: u8) -> Result<(), String> {
        self.write_id(x, y, z, id)
    }

    fn write_meta_raw(&mut self, x: i32, y: i32, z: i32, meta: u8) -> Result<(), String> {
        self.write_meta(x, y, z, meta)
    }

    fn area_loaded(&self, x: i32, y: i32, z: i32, radius: i32) -> Result<bool, String> {
        if radius < 0 {
            return Ok(false);
        }
        let (Some(x0), Some(x1), Some(y0), Some(y1), Some(z0), Some(z1)) = (
            x.checked_sub(radius),
            x.checked_add(radius),
            y.checked_sub(radius),
            y.checked_add(radius),
            z.checked_sub(radius),
            z.checked_add(radius),
        ) else {
            return Ok(false);
        };
        if y0 < 0 || y1 >= 128 {
            return Ok(false);
        }
        let (cx0, _) = split_block_coord(x0);
        let (cx1, _) = split_block_coord(x1);
        let (cz0, _) = split_block_coord(z0);
        let (cz1, _) = split_block_coord(z1);
        for cx in cx0..=cx1 {
            for cz in cz0..=cz1 {
                if !self.loaded_chunk(cx, cz) {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    fn is_normal_cube(&self, x: i32, y: i32, z: i32) -> Result<bool, String> {
        let block = self.read_cell(x, y, z)?;
        if block.id == 0 {
            return Ok(false);
        }
        let state = (block.id, block.metadata);
        if self.mapped_states.contains(&state) {
            return Ok(self.full_cube_states.contains(&state));
        }
        // Same fallback as the viewer's tick adapter for states with
        // no verified mapping at all.
        Ok(beta_core::light::opacity_level(block.id) == 255)
    }

    fn notify_light(&mut self, _x: i32, _y: i32, _z: i32) -> Result<(), String> {
        // Light itself is recomputed by the caller at publication
        // (relight of id-changed cells, torch 76 included); the
        // working clone only carries block id/meta.
        Ok(())
    }

    fn entity_present(&self, kind: PlateKind, x: i32, y: i32, z: i32) -> Result<bool, String> {
        match kind {
            // Wooden plate: native `b(null)` accepts any entity; the
            // only entity the viewer can supply is the player, as an
            // AABB intersecting the plate box.
            PlateKind::Wood => Ok(self
                .player_aabb
                .is_some_and(|player| player.intersects(plate_box(x, y, z)))),
            // Stone plate: native `a(ls)` accepts mobs only. Mob/any
            // queries are unavailable in the viewer (see module doc),
            // and the player is natively rejected, so this is false.
            PlateKind::Stone => Ok(false),
        }
    }

    fn record_spawn(&mut self, rec: &SpawnRecord) -> Result<(), String> {
        self.spawns.push(rec.clone());
        Ok(())
    }

    fn record_sound(
        &mut self,
        name: &str,
        volume: f32,
        pitch_bits: u32,
        pos: (f64, f64, f64),
    ) -> Result<(), String> {
        self.sounds.push(RecordedSound {
            name: name.to_string(),
            volume,
            pitch_bits,
            position: pos,
        });
        Ok(())
    }

    fn record_fx(&mut self, name: &str, args: [f64; 6]) -> Result<(), String> {
        self.fx.push(RecordedFx {
            name: name.to_string(),
            args,
        });
        Ok(())
    }

    fn record_area_update(
        &mut self,
        _x0: i32,
        _y0: i32,
        _z0: i32,
        _x1: i32,
        _y1: i32,
        _z1: i32,
    ) -> Result<(), String> {
        self.area_updates += 1;
        Ok(())
    }

    fn piston_tile(&self, x: i32, y: i32, z: i32) -> Result<Option<PistonTile>, String> {
        Ok(self.piston_tiles.get(&(x, y, z)).copied())
    }

    fn set_piston_tile(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        tile: Option<PistonTile>,
    ) -> Result<(), String> {
        match tile {
            Some(tile) => {
                self.piston_tiles.insert((x, y, z), tile);
            }
            None => {
                self.piston_tiles.remove(&(x, y, z));
            }
        }
        Ok(())
    }

    fn dispenser_items(
        &self,
        x: i32,
        y: i32,
        z: i32,
    ) -> Result<[Option<ItemStackCore>; 9], String> {
        Ok(self
            .dispenser_items
            .get(&(x, y, z))
            .copied()
            .unwrap_or([None; 9]))
    }

    fn set_dispenser_items(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        items: [Option<ItemStackCore>; 9],
    ) -> Result<(), String> {
        if items.iter().all(Option::is_none) {
            self.dispenser_items.remove(&(x, y, z));
        } else {
            self.dispenser_items.insert((x, y, z), items);
        }
        Ok(())
    }
}

/// Pre-transaction snapshot used to rebuild the core runtime after a
/// failed transaction (see the module-level failure note).
struct CoreSnapshot {
    time: i64,
    queue: QueueSnapshot,
    scene: BlockScene,
    player_aabb: Option<Aabb>,
    piston_tiles: BTreeMap<Position, PistonTile>,
    dispenser_items: BTreeMap<Position, [Option<ItemStackCore>; 9]>,
}

/// The viewer's separate redstone runtime: one core
/// `RedstoneRuntime<BlockSceneAdapter>` (own tick queue and world
/// time), a 50 ms accumulator for the main loop, and the persistent
/// piston-tile / dispenser-item side tables held by the adapter.
pub struct ViewerRedstoneRuntime {
    core: CoreRuntime<BlockSceneAdapter>,
    seed: i64,
    accumulator: Duration,
    mapped_states: BTreeSet<(u8, u8)>,
    full_cube_states: BTreeSet<(u8, u8)>,
    fail_after_writes: Option<usize>,
}

impl ViewerRedstoneRuntime {
    /// Start at world time 0 with an empty normal-cube table (the
    /// opacity fallback in the adapter covers unmapped states).
    #[must_use]
    pub fn new(seed: i64) -> Self {
        Self::with_normal_cubes(seed, BTreeSet::new(), BTreeSet::new())
    }

    #[must_use]
    pub fn with_normal_cubes(
        seed: i64,
        mapped_states: BTreeSet<(u8, u8)>,
        full_cube_states: BTreeSet<(u8, u8)>,
    ) -> Self {
        let adapter = BlockSceneAdapter::with_normal_cubes(
            BlockScene::new(
                beta_core::block::BlockSceneBounds::new(0, 0, 1, 1).expect("valid empty bounds"),
                Vec::new(),
            )
            .expect("valid empty scene"),
            mapped_states.clone(),
            full_cube_states.clone(),
        );
        let mut core = CoreRuntime::new(adapter);
        core.set_seed(seed);
        Self {
            core,
            seed,
            accumulator: Duration::ZERO,
            mapped_states,
            full_cube_states,
            fail_after_writes: None,
        }
    }

    #[must_use]
    pub const fn world_time(&self) -> i64 {
        self.core.time()
    }

    #[must_use]
    pub fn queue(&self) -> &TickQueue {
        self.core.queue()
    }

    #[must_use]
    pub fn pending(&self) -> usize {
        self.core.queue().pending()
    }

    #[must_use]
    pub fn adapter(&self) -> &BlockSceneAdapter {
        self.core.world()
    }

    /// Queue entries in native `(due, sequence)` order.
    #[must_use]
    pub fn queue_entries(&self) -> Vec<ScheduledTick> {
        self.core.queue().entries().copied().collect()
    }

    /// Inject a write failure for tests: the Nth write (1-based) of
    /// each transaction fails before it is applied. `None` clears it.
    pub fn set_fail_after_writes(&mut self, fail_after: Option<usize>) {
        self.fail_after_writes = fail_after;
    }

    /// Preload one dispenser's items (the viewer has no dispenser
    /// inventory UI; loaded-world tile contents are not carried by
    /// `BlockScene`, so this is also the seam a future loader uses).
    pub fn set_dispenser_items(&mut self, position: Position, items: [Option<ItemStackCore>; 9]) {
        let world = self.core.world_mut();
        let _ = world.set_dispenser_items(position.0, position.1, position.2, items);
    }

    #[must_use]
    pub fn dispenser_items(&self, position: Position) -> [Option<ItemStackCore>; 9] {
        self.core
            .world()
            .dispenser_items(position.0, position.1, position.2)
            .unwrap_or([None; 9])
    }

    #[must_use]
    pub fn piston_tile(&self, position: Position) -> Option<PistonTile> {
        self.core
            .world()
            .piston_tile(position.0, position.1, position.2)
            .ok()
            .flatten()
    }

    pub fn accumulate(&mut self, elapsed: Duration) {
        self.accumulator = self.accumulator.saturating_add(elapsed);
    }

    #[must_use]
    pub fn ticks_due(&self) -> u128 {
        self.accumulator.as_nanos() / REDSTONE_TICK.as_nanos()
    }

    pub fn clear_clock(&mut self) {
        self.accumulator = Duration::ZERO;
    }

    /// One 50 ms step: pump the separate redstone queue at the current
    /// world time, poll pressure plates under the player
    /// (`steppedOn`), then advance this runtime's own world time by
    /// one. On failure the pre-transaction snapshot is restored and
    /// nothing is published.
    pub fn tick(
        &mut self,
        scene: &BlockScene,
        player_aabb: Option<Aabb>,
    ) -> ViewerRedstoneResult<RedstoneOutcome> {
        let (pump, mut outcome) = self.transaction(scene, player_aabb, |core| {
            let pump = core.pump(false).map_err(ViewerRedstoneError::from)?;
            poll_pressure_plates(core)?;
            core.set_time(core.time().wrapping_add(1));
            Ok(pump)
        })?;
        outcome.pump_processed = pump.processed;
        outcome.pump_remaining = pump.remaining;
        self.accumulator = self.accumulator.saturating_sub(REDSTONE_TICK);
        Ok(outcome)
    }

    /// Native click (`uu.a(fd,III,gs)`) through the core runtime:
    /// lever toggles, button pulses for 20 ticks, wooden door toggles
    /// (power reasserts it at the next neighbour change), iron door
    /// is a handled no-op. Returns `handled` in the outcome.
    pub fn activate(
        &mut self,
        scene: &BlockScene,
        position: Position,
        player_aabb: Option<Aabb>,
    ) -> ViewerRedstoneResult<RedstoneOutcome> {
        let (handled, outcome) = self.transaction(scene, player_aabb, |core| {
            core.activate(position.0, position.1, position.2)
                .map_err(ViewerRedstoneError::from)
        })?;
        let mut outcome = outcome;
        outcome.handled = handled;
        Ok(outcome)
    }

    /// One native neighbour notification (`fd.i`) for an externally
    /// published edit: circuits see the change through the runtime
    /// exactly as `lm.a` would have notified them.
    pub fn notify_neighbors(
        &mut self,
        scene: &BlockScene,
        position: Position,
        changed_id: u8,
        player_aabb: Option<Aabb>,
    ) -> ViewerRedstoneResult<RedstoneOutcome> {
        let (_, outcome) = self.transaction(scene, player_aabb, |core| {
            core.notify_neighbors(position.0, position.1, position.2, changed_id)
                .map_err(ViewerRedstoneError::from)
        })?;
        Ok(outcome)
    }

    fn snapshot(&self, scene: BlockScene, player_aabb: Option<Aabb>) -> CoreSnapshot {
        let world = self.core.world();
        CoreSnapshot {
            time: self.core.time(),
            queue: self.core.queue().snapshot(),
            scene,
            player_aabb,
            piston_tiles: world.piston_tiles.clone(),
            dispenser_items: world.dispenser_items.clone(),
        }
    }

    fn restore(&mut self, snapshot: CoreSnapshot) {
        let mut adapter = BlockSceneAdapter::with_normal_cubes(
            snapshot.scene,
            self.mapped_states.clone(),
            self.full_cube_states.clone(),
        );
        adapter.player_aabb = snapshot.player_aabb;
        adapter.piston_tiles = snapshot.piston_tiles;
        adapter.dispenser_items = snapshot.dispenser_items;
        adapter.fail_after_writes = self.fail_after_writes;
        let mut fresh = CoreRuntime::new(adapter);
        fresh.set_seed(self.seed);
        fresh.set_time(snapshot.time);
        // Rebuild the queue with its due times; schedule order keeps
        // the native (due, sequence) relative order of the entries.
        // Burnout/RNG state cannot be injected (see module doc).
        for entry in &snapshot.queue.entries {
            let raw = entry.due.wrapping_sub(snapshot.time);
            let delay = i32::try_from(raw).unwrap_or(if raw < 0 { i32::MIN } else { i32::MAX });
            let _ = fresh.schedule(entry.x, entry.y, entry.z, entry.id, delay);
        }
        let _ = fresh.take_events();
        self.core = fresh;
    }

    fn transaction<T>(
        &mut self,
        scene: &BlockScene,
        player_aabb: Option<Aabb>,
        operation: impl FnOnce(&mut CoreRuntime<BlockSceneAdapter>) -> ViewerRedstoneResult<T>,
    ) -> ViewerRedstoneResult<(T, RedstoneOutcome)> {
        {
            let world = self.core.world_mut();
            world.scene = scene.clone();
            world.player_aabb = player_aabb;
            world.changed.clear();
            world.spawns.clear();
            world.sounds.clear();
            world.fx.clear();
            world.area_updates = 0;
            world.writes = 0;
            world.fail_after_writes = self.fail_after_writes;
        }
        let snapshot = self.snapshot(scene.clone(), player_aabb);
        match operation(&mut self.core) {
            Ok(value) => {
                let events = self.core.take_events();
                let world = self.core.world_mut();
                let outcome = RedstoneOutcome {
                    scene: world.scene.clone(),
                    changed: world.changed.iter().copied().collect(),
                    events,
                    spawns: std::mem::take(&mut world.spawns),
                    sounds: std::mem::take(&mut world.sounds),
                    fx: std::mem::take(&mut world.fx),
                    area_updates: world.area_updates,
                    handled: false,
                    pump_processed: 0,
                    pump_remaining: false,
                    world_time: self.core.time(),
                };
                Ok((value, outcome))
            }
            Err(error) => {
                let _ = self.core.take_events();
                self.restore(snapshot);
                Err(error)
            }
        }
    }
}

/// Poll `steppedOn` for every plate cell overlapping the supplied
/// player AABB (expanded by one cell so a plate at the feet is
/// included). Deterministic x/y/z scan order; the core early-outs on
/// already-pressed plates, and the scheduled 20-tick update releases
/// a plate the player has left.
fn poll_pressure_plates(core: &mut CoreRuntime<BlockSceneAdapter>) -> ViewerRedstoneResult<()> {
    let Some(player) = core.world().player_aabb else {
        return Ok(());
    };
    let (x0, x1) = (
        player.min[0].floor() as i32 - 1,
        player.max[0].floor() as i32 + 1,
    );
    let (y0, y1) = (
        player.min[1].floor() as i32 - 1,
        player.max[1].floor() as i32 + 1,
    );
    let (z0, z1) = (
        player.min[2].floor() as i32 - 1,
        player.max[2].floor() as i32 + 1,
    );
    let mut plates = Vec::new();
    for x in x0..=x1 {
        for y in y0..=y1 {
            for z in z0..=z1 {
                if player.intersects(plate_box(x, y, z))
                    && let Ok(id) = core.world().block_id(x, y, z)
                    && matches!(id, PLATE_WOOD_ID | PLATE_STONE_ID)
                {
                    plates.push((x, y, z));
                }
            }
        }
    }
    for (x, y, z) in plates {
        core.stepped_on(x, y, z)
            .map_err(ViewerRedstoneError::from)?;
    }
    Ok(())
}
