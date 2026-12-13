//! One bounded 20 Hz tick runtime for the viewer (TICKS-001-A03).
//!
//! Ordering inside one world tick follows native `fd.l()`: the scheduled
//! queue is pumped first (`fd.a(false)`, at most 1000 entries, removed
//! before each callback), then live falling sand/gravel entities tick, then
//! the random block pass runs (`fd.n()` — cave/weather branches plus 80
//! selections per active chunk). All queue and random-state semantics come
//! from the accepted core models (`TickQueue`, `RandomTickState` via
//! `GrassRuntime`); this module only adapts them to a caller-supplied
//! [`TickWorld`].
//!
//! The random pass runs only when every chunk in the caller's explicit
//! active-chunk list is loaded. A partially loaded set skips the whole
//! pass without advancing the shared LCG or world RNG (the viewer supplies
//! the native ±9-chunk neighbourhood of the player and logs the skip).
//! Chunk order is the caller's deterministic list, never claimed as the
//! JVM `HashSet` iteration order.
//!
//! Scheduling requests made by callbacks (fire reschedules itself every
//! 40 ticks; a moved sand/gravel block schedules the one above it) are
//! buffered in the world adapter and flushed into the queue at phase
//! boundaries with a fresh ±8 area check, preserving native due times and
//! sequence order. Fluid blocks scheduled this way are not transitioned
//! here: the pre-existing FLUIDS runtime and its own queue are untouched
//! and keep running in their established slot in the viewer frame loop
//! (ahead of this runtime; a future redstone step belongs between the
//! fluid loop and the random pass, not inside this module).
//!
//! Failure behaviour: [`TickRuntime::tick`] runs on a clone and commits
//! only on success, so a world error leaves time, queue, random state and
//! falling entities exactly as they were. World edits already applied to
//! the caller's world before the error are the caller's responsibility
//! (the viewer passes a working scene clone and discards it on error).
//! Falling-entity spawns are bounded: attempts past
//! [`MAX_FALLING_ENTITIES`](beta_viewer::falling_runtime::MAX_FALLING_ENTITIES)
//! are refused, counted in the report, and do not stop the pump.
//!
//! Everything here is in-memory disposable scene state: no save writes,
//! no persistence of the queue or RNG (the core snapshot format belongs
//! to SAVE-001).

use beta_core::{
    falling_entity_tick::{FallingAction, FallingState},
    geometry::Aabb,
    grass_tick::GrassWorld,
    random_block_runtime::{self, Dispatch, RandomBlockWorld},
    random_tick::{RandomTickError, RandomTickState, RandomTickWorld},
    sand_fall::{self, SandTick},
    tick_queue::{QueueError, ScheduleContext, ScheduleOutcome, ScheduledTick, TickQueue},
};
use beta_viewer::falling_runtime::{FallingEntities, RuntimeError as FallingRuntimeError};

use crate::grass_runtime::GrassRuntime;

pub type Position = (i32, i32, i32);

/// A callback's request to schedule one block tick. Requests are buffered
/// by the world adapter (fire/sand callbacks cannot borrow the queue) and
/// flushed by the runtime with the area check applied at flush time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScheduleRequest {
    pub position: Position,
    pub id: u8,
    pub delay: i32,
}

/// World surface for one tick. Implementations combine the accepted
/// random-block dispatch world and random-tick world (both with
/// `Error = String`; unloaded cells are errors, never implicit air) with
/// the loaded-area queries and buffered scheduling the unified queue
/// needs.
pub trait TickWorld: RandomBlockWorld<Error = String> + RandomTickWorld<Error = String> {
    /// Native `fd.a` area check: every chunk overlapping the
    /// `position ± radius` box is loaded and the box fits `0..128` in Y.
    fn area_loaded(&self, position: Position, radius: i32) -> bool;
    /// Whether one chunk is present in the loaded scene.
    fn chunk_loaded(&self, chunk_x: i32, chunk_z: i32) -> bool;
    /// Buffer one schedule request from a callback.
    fn queue_schedule(&mut self, request: ScheduleRequest);
    /// Drain buffered schedule requests in callback order.
    fn take_pending_schedules(&mut self) -> Vec<ScheduleRequest>;
    /// Confirmed colliders overlapping `area` (the viewer passes
    /// `Scene::colliders_in` over a small box around each entity).
    fn colliders_in(&self, area: Aabb) -> Result<Vec<Aabb>, String>;
}

/// What happened to the random pass of one tick.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RandomReport {
    /// Every active chunk ticked; counts are selections/callbacks total.
    Completed {
        chunks: usize,
        selections: usize,
        callbacks: usize,
    },
    /// At least one active chunk was not loaded: the pass was skipped
    /// whole, with no LCG or world-RNG advance.
    SkippedUnloaded { chunk_x: i32, chunk_z: i32 },
    /// The caller supplied an empty active set.
    #[default]
    SkippedEmpty,
}

/// Observable outcome of one [`TickRuntime::tick`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TickReport {
    /// World time at the start of the tick (the pump time).
    pub world_time: i64,
    /// Entries the bounded pump processed this tick (<= 1000).
    pub pump_processed: usize,
    /// Whether entries remain queued after the pump.
    pub pump_remaining: bool,
    /// Pump entries for fluid ids, skipped here: the FLUIDS runtime owns
    /// fluid transitions in its own queue and slot.
    pub pump_fluid_skipped: usize,
    /// Pump entries whose id has no in-scope callback.
    pub pump_unsupported: usize,
    /// Buffered schedule requests flushed after the pump/falling/random
    /// phases, by outcome.
    pub schedules_queued: usize,
    pub schedules_duplicate: usize,
    pub schedules_unloaded: usize,
    /// Falling entities spawned by sand/gravel pump callbacks.
    pub falling_spawned: usize,
    /// Spawn attempts refused by the 64-entity viewer bound.
    pub falling_refused_capacity: usize,
    /// Falling entities ticked this tick.
    pub falling_ticked: usize,
    /// Landings whose accepted model decided `DropItem`; the viewer
    /// records them for its drop path instead of placing a block.
    pub falling_drops: Vec<(Position, u8)>,
    /// Random pass outcome.
    pub random: RandomReport,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TickRuntimeError {
    Queue(QueueError),
    Random(RandomTickError<String>),
    Falling(FallingRuntimeError),
    World(String),
}

impl std::fmt::Display for TickRuntimeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Queue(error) => write!(formatter, "scheduled tick queue: {error}"),
            Self::Random(error) => write!(formatter, "random tick pass: {error}"),
            Self::Falling(error) => write!(formatter, "falling entity tick: {error}"),
            Self::World(message) => formatter.write_str(message),
        }
    }
}

impl From<QueueError> for TickRuntimeError {
    fn from(error: QueueError) -> Self {
        Self::Queue(error)
    }
}

/// The viewer's single scheduled+random tick state: one shared core
/// `TickQueue`, the shared random state (held by `GrassRuntime`), and the
/// bounded falling-entity collection.
#[derive(Debug, Clone, PartialEq)]
pub struct TickRuntime {
    world_time: i64,
    queue: TickQueue,
    grass: GrassRuntime,
    falling: FallingEntities,
    skipped_random_passes: u64,
}

impl TickRuntime {
    /// Start at world time 0 with the shared random state seeded from the
    /// world seed (see `GrassRuntime::new`).
    pub fn new(world_seed: i64) -> Self {
        Self {
            world_time: 0,
            queue: TickQueue::new(),
            grass: GrassRuntime::new(world_seed),
            falling: FallingEntities::new(),
            skipped_random_passes: 0,
        }
    }

    #[must_use]
    pub const fn world_time(&self) -> i64 {
        self.world_time
    }

    #[must_use]
    pub const fn queue(&self) -> &TickQueue {
        &self.queue
    }

    /// The shared `fd.g`/`fd.r` state every random callback consumes.
    #[must_use]
    pub const fn random_state(&self) -> &RandomTickState {
        self.grass.state()
    }

    #[must_use]
    pub const fn falling_entities(&self) -> &FallingEntities {
        &self.falling
    }

    #[must_use]
    pub fn pending_scheduled(&self) -> usize {
        self.queue.pending()
    }

    /// How many ticks had their random pass skipped as unloaded/empty.
    #[must_use]
    pub const fn skipped_random_passes(&self) -> u64 {
        self.skipped_random_passes
    }

    /// Queue one tick against an explicit area/block check (the native
    /// `fd.c` inputs). The sequence number is consumed on every call.
    pub fn schedule(
        &mut self,
        position: Position,
        id: u8,
        delay: i32,
        area_loaded: bool,
        world_block: u8,
    ) -> Result<ScheduleOutcome, TickRuntimeError> {
        Ok(self.queue.schedule(
            position.0,
            position.1,
            position.2,
            id,
            delay,
            ScheduleContext::new(self.world_time, area_loaded, false, world_block),
        )?)
    }

    /// Queue one tick, computing the ±8 area check and current block from
    /// the world. An unreadable (unloaded) cell counts as unloaded.
    pub fn schedule_with_world<W: TickWorld>(
        &mut self,
        world: &W,
        position: Position,
        id: u8,
        delay: i32,
    ) -> Result<ScheduleOutcome, TickRuntimeError> {
        let area_loaded = world.area_loaded(position, 8);
        let world_block = block_id(world, position).unwrap_or(0);
        self.schedule(position, id, delay, area_loaded, world_block)
    }

    /// Run one full world tick: pump, falling entities, random pass.
    /// On any error this runtime is left exactly as before the call.
    pub fn tick<W: TickWorld>(
        &mut self,
        world: &mut W,
        active_chunks: &[(i32, i32)],
    ) -> Result<TickReport, TickRuntimeError> {
        let mut working = self.clone();
        let report = working.tick_inner(world, active_chunks)?;
        *self = working;
        Ok(report)
    }

    fn tick_inner<W: TickWorld>(
        &mut self,
        world: &mut W,
        active_chunks: &[(i32, i32)],
    ) -> Result<TickReport, TickRuntimeError> {
        let world_time = self.world_time;
        let mut report = TickReport {
            world_time,
            ..TickReport::default()
        };

        {
            let queue = &mut self.queue;
            let grass = &mut self.grass;
            let falling = &mut self.falling;
            let outcome = queue.pump(world_time, false, |_queue, tick| {
                execute_scheduled(tick, world, grass, falling, &mut report)
            })?;
            report.pump_processed = outcome.processed;
            report.pump_remaining = outcome.remaining;
        }
        self.flush_pending_schedules(world, &mut report)?;
        self.tick_falling(world, &mut report)?;
        self.flush_pending_schedules(world, &mut report)?;
        report.random = self.run_random_pass(world, active_chunks)?;
        self.flush_pending_schedules(world, &mut report)?;

        self.world_time = self.world_time.wrapping_add(1);
        Ok(report)
    }

    fn flush_pending_schedules<W: TickWorld>(
        &mut self,
        world: &mut W,
        report: &mut TickReport,
    ) -> Result<(), TickRuntimeError> {
        for request in world.take_pending_schedules() {
            let area_loaded = world.area_loaded(request.position, 8);
            let world_block = block_id(world, request.position).unwrap_or(0);
            match self.schedule(
                request.position,
                request.id,
                request.delay,
                area_loaded,
                world_block,
            )? {
                ScheduleOutcome::Queued => report.schedules_queued += 1,
                ScheduleOutcome::Duplicate => report.schedules_duplicate += 1,
                ScheduleOutcome::Unloaded | ScheduleOutcome::RemoteSkipped => {
                    report.schedules_unloaded += 1
                }
                // The runtime never schedules as remote.
                ScheduleOutcome::RemoteCallback(_) => report.schedules_unloaded += 1,
            }
        }
        Ok(())
    }

    fn tick_falling<W: TickWorld>(
        &mut self,
        world: &mut W,
        report: &mut TickReport,
    ) -> Result<(), TickRuntimeError> {
        let outcomes = self
            .falling
            .tick_all(
                |state| {
                    let area = Aabb::new(
                        [
                            state.position[0] - 1.0,
                            state.position[1] - 2.0,
                            state.position[2] - 1.0,
                        ],
                        [
                            state.position[0] + 1.0,
                            state.position[1] + 2.0,
                            state.position[2] + 1.0,
                        ],
                    );
                    world
                        .colliders_in(area)
                        .map_err(|_| FallingRuntimeError::UnavailableCell)
                },
                |position| block_id(world, position).ok(),
            )
            .map_err(TickRuntimeError::Falling)?;
        report.falling_ticked = outcomes.len();
        for outcome in &outcomes {
            for action in &outcome.actions {
                match action {
                    FallingAction::RemoveSource => {
                        set_block(world, outcome.position, 0)?;
                    }
                    FallingAction::CheckPlacement => {}
                    FallingAction::PlaceBlock => {
                        set_block(world, outcome.position, outcome.state.block_id)?;
                        queue_sand_above(world, outcome.position);
                    }
                    FallingAction::DropItem => {
                        report
                            .falling_drops
                            .push((outcome.position, outcome.state.block_id));
                    }
                }
            }
        }
        Ok(())
    }

    fn run_random_pass<W: TickWorld>(
        &mut self,
        world: &mut W,
        active_chunks: &[(i32, i32)],
    ) -> Result<RandomReport, TickRuntimeError> {
        if active_chunks.is_empty() {
            self.skipped_random_passes += 1;
            return Ok(RandomReport::SkippedEmpty);
        }
        for &(chunk_x, chunk_z) in active_chunks {
            if !world.chunk_loaded(chunk_x, chunk_z) {
                self.skipped_random_passes += 1;
                return Ok(RandomReport::SkippedUnloaded { chunk_x, chunk_z });
            }
        }
        let mut selections = 0;
        let mut callbacks = 0;
        for &(chunk_x, chunk_z) in active_chunks {
            let outcome = self
                .grass
                .tick_chunk(world, chunk_x, chunk_z)
                .map_err(TickRuntimeError::Random)?;
            selections += outcome.selections.len();
            callbacks += outcome
                .selections
                .iter()
                .filter(|selection| selection.callback)
                .count();
        }
        Ok(RandomReport::Completed {
            chunks: active_chunks.len(),
            selections,
            callbacks,
        })
    }
}

/// Block id through the dispatch-world surface (the random-tick world has
/// a same-named method; the pump always reads via the dispatch surface).
fn block_id<W: TickWorld>(world: &W, position: Position) -> Result<u8, String> {
    <W as GrassWorld>::block(world, position.0, position.1, position.2)
}

fn set_block<W: TickWorld>(
    world: &mut W,
    position: Position,
    id: u8,
) -> Result<(), TickRuntimeError> {
    <W as RandomBlockWorld>::set_block(world, position, id).map_err(TickRuntimeError::World)?;
    Ok(())
}

/// After a sand/gravel cell is vacated or filled, the native neighbour
/// notification schedules a sand/gravel block directly above it (delay 3).
fn queue_sand_above<W: TickWorld>(world: &mut W, position: Position) {
    let Some(above_y) = position.1.checked_add(1) else {
        return;
    };
    let above = (position.0, above_y, position.2);
    if let Ok(above_id) = block_id(world, above)
        && matches!(above_id, 12 | 13)
    {
        world.queue_schedule(ScheduleRequest {
            position: above,
            id: above_id,
            delay: i32::from(sand_fall::native_schedule_delay()),
        });
    }
}

/// One pumped entry, after the core queue already removed it. Entries for
/// unloaded areas, stale block ids and id 0 are dropped without a
/// callback, exactly like native `fd.a(Z)`.
fn execute_scheduled<W: TickWorld>(
    tick: ScheduledTick,
    world: &mut W,
    grass: &mut GrassRuntime,
    falling: &mut FallingEntities,
    report: &mut TickReport,
) -> Result<(), TickRuntimeError> {
    let position: Position = (tick.x, tick.y, tick.z);
    if tick.id == 0 {
        return Ok(());
    }
    if !world.area_loaded(position, 8) {
        return Ok(());
    }
    if block_id(world, position).map_err(TickRuntimeError::World)? != tick.id {
        return Ok(());
    }
    match tick.id {
        12 | 13 => execute_sand(position, tick.id, world, falling, report),
        8..=11 => {
            // Fluids transition in the untouched FLUIDS runtime/queue.
            report.pump_fluid_skipped += 1;
            Ok(())
        }
        _ => {
            let dispatch =
                random_block_runtime::tick_selected(world, position, &mut grass.state_mut().rng)
                    .map_err(TickRuntimeError::World)?;
            match dispatch {
                Dispatch::Handled | Dispatch::IncompleteNeighborhood => {}
                Dispatch::Fluid(_) => report.pump_fluid_skipped += 1,
                Dispatch::Unsupported(_) => report.pump_unsupported += 1,
            }
            Ok(())
        }
    }
}

/// Sand/gravel pump callback through the accepted `sand_fall` decision:
/// spawn a bounded falling entity, fall instantly, or stay. The source
/// block is not erased by a spawn (the entity removes it when it ticks).
fn execute_sand<W: TickWorld>(
    position: Position,
    id: u8,
    world: &mut W,
    falling: &mut FallingEntities,
    report: &mut TickReport,
) -> Result<(), TickRuntimeError> {
    let fully_loaded = world.area_loaded(position, 32);
    let mut read_error: Option<String> = None;
    let decision = sand_fall::scheduled_tick(position.1, fully_loaded, false, |y| {
        match block_id(world, (position.0, y, position.2)) {
            Ok(block) => Some(block),
            Err(error) => {
                if read_error.is_none() {
                    read_error = Some(error);
                }
                None
            }
        }
    });
    let Some(decision) = decision else {
        return Err(TickRuntimeError::World(
            read_error.unwrap_or_else(|| "sand column unavailable".to_string()),
        ));
    };
    match decision {
        SandTick::Unchanged => Ok(()),
        SandTick::SpawnFallingEntity => {
            let center = [
                f64::from(position.0) + 0.5,
                f64::from(position.1) + 0.5,
                f64::from(position.2) + 0.5,
            ];
            let state = FallingState {
                block_id: id,
                age: 0,
                position: center,
                previous_position: center,
                velocity: [0.0; 3],
                dead: false,
            };
            match falling.spawn(state) {
                Ok(_) => {
                    report.falling_spawned += 1;
                    Ok(())
                }
                Err(FallingRuntimeError::TooManyEntities) => {
                    report.falling_refused_capacity += 1;
                    Ok(())
                }
                Err(error) => Err(TickRuntimeError::Falling(error)),
            }
        }
        SandTick::InstantFall { landing_y } => {
            set_block(world, position, 0)?;
            if let Some(landing_y) = landing_y {
                set_block(world, (position.0, landing_y, position.2), id)?;
            }
            queue_sand_above(world, position);
            Ok(())
        }
    }
}
