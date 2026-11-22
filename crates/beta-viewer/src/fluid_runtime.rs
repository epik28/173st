//! Fixed-step driver for the bounded water/lava fluid transition.
//!
//! This is the viewer-side generalization of `water_runtime`: it owns only
//! logical time, the ordered due queue and the three explicitly captured
//! queue-seeding operations. Every block transition decision is delegated to
//! `beta_core::fluids`; no fluid rule is reimplemented here. Inputs are
//! disposable in-memory cells; the runtime never reads or writes a save.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use beta_core::fluids::{
    Bounds, FluidBlock, FluidCell, FluidError, FluidEvent, FluidPos, FluidTick, FluidTickInput,
    FluidTickResult, LAVA_FLOW, MAX_FLUID_TICKS, TickAction, TickTrigger, WATER_FLOW,
    changed_positions, tick_delay, transition_fluid_ticks,
};

/// 20 Hz fixed step, unchanged from the accepted water runtime.
pub const FLUID_TICK: Duration = Duration::from_millis(50);

/// Fixed synthetic RNG seed. Random-tick behaviour is not part of the viewer
/// loop; a fixed seed keeps the delegated lava transitions deterministic.
const RNG_SEED: i64 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapturedFluidSeedAction {
    /// Place a flowing block (id 8 for water, 10 for lava) in an empty cell.
    PlaceFlowing { position: FluidPos, id: u8 },
    /// The captured "solid placed west of a still source, then notify" case.
    PlaceAdjacentSolidAndNotify { position: FluidPos },
    /// The captured "support below a still source removed, then notify" case.
    RemoveSourceSupportAndNotify { position: FluidPos },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FluidSeedResult {
    pub cells: BTreeMap<FluidPos, FluidCell>,
    pub events: Vec<FluidEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FluidRuntime {
    world_time: i64,
    accumulator: Duration,
    queue: Vec<FluidTick>,
    last_events: Vec<FluidEvent>,
    dimension: i32,
}

impl Default for FluidRuntime {
    fn default() -> Self {
        Self::with_dimension(0)
    }
}

impl FluidRuntime {
    /// `dimension == -1` is the nether branch evidenced by the native corpus;
    /// every other value uses the overworld transition path.
    #[must_use]
    pub fn with_dimension(dimension: i32) -> Self {
        Self {
            world_time: 0,
            accumulator: Duration::ZERO,
            queue: Vec::new(),
            last_events: Vec::new(),
            dimension,
        }
    }

    #[must_use]
    pub fn world_time(&self) -> i64 {
        self.world_time
    }

    #[must_use]
    pub fn queue(&self) -> &[FluidTick] {
        &self.queue
    }

    #[must_use]
    pub fn last_events(&self) -> &[FluidEvent] {
        &self.last_events
    }

    pub fn accumulate(&mut self, elapsed: Duration) {
        self.accumulator = self.accumulator.saturating_add(elapsed);
    }

    #[must_use]
    pub fn ticks_due(&self) -> u128 {
        self.accumulator.as_nanos() / FLUID_TICK.as_nanos()
    }

    pub fn clear_clock(&mut self) {
        self.accumulator = Duration::ZERO;
    }

    /// Applies one of the three explicitly captured native queue-seeding
    /// operations. The operation and queue commit atomically; `Unloaded`
    /// cells are rejected explicitly rather than treated as air. These cases
    /// do not define general world-load or neighbor-notification behavior.
    pub fn apply_captured_seed(
        &mut self,
        cells: BTreeMap<FluidPos, FluidCell>,
        action: CapturedFluidSeedAction,
    ) -> Result<FluidSeedResult, FluidError> {
        let mut next_queue = self.queue.clone();
        let mut next_cells = cells;
        let mut events = Vec::new();
        match action {
            CapturedFluidSeedAction::PlaceFlowing { position, id } => {
                if id != WATER_FLOW && id != LAVA_FLOW {
                    return Err(FluidError::InvalidState {
                        position,
                        id,
                        metadata: 0,
                    });
                }
                let before = loaded(&next_cells, position)?;
                if before.id != 0 {
                    return Err(FluidError::InvalidState {
                        position,
                        id: before.id,
                        metadata: before.metadata,
                    });
                }
                schedule_request(position, id, self.world_time, &mut next_queue, &mut events)?;
                edit_cell(
                    &mut next_cells,
                    position,
                    FluidBlock { id, metadata: 0 },
                    &mut events,
                )?;
            }
            CapturedFluidSeedAction::PlaceAdjacentSolidAndNotify { position } => {
                let before = loaded(&next_cells, position)?;
                let source = (
                    position
                        .0
                        .checked_sub(1)
                        .ok_or(FluidError::CoordinateOverflow)?,
                    position.1,
                    position.2,
                );
                let support = (
                    source.0,
                    source
                        .1
                        .checked_sub(1)
                        .ok_or(FluidError::CoordinateOverflow)?,
                    source.2,
                );
                let still = loaded(&next_cells, source)?;
                let flowing = still_to_flowing(still.id);
                if before.id != 0
                    || still.metadata != 0
                    || flowing.is_none()
                    || loaded(&next_cells, support)?.id != 1
                {
                    return Ok(FluidSeedResult {
                        cells: next_cells,
                        events,
                    });
                }
                let flowing = flowing.expect("checked above");
                edit_cell(
                    &mut next_cells,
                    position,
                    FluidBlock { id: 1, metadata: 0 },
                    &mut events,
                )?;
                events.push(FluidEvent::Neighbor { position, id: 1 });
                schedule_request(
                    source,
                    flowing,
                    self.world_time,
                    &mut next_queue,
                    &mut events,
                )?;
                edit_cell(
                    &mut next_cells,
                    source,
                    FluidBlock {
                        id: flowing,
                        metadata: 0,
                    },
                    &mut events,
                )?;
                schedule_request(
                    source,
                    flowing,
                    self.world_time,
                    &mut next_queue,
                    &mut events,
                )?;
            }
            CapturedFluidSeedAction::RemoveSourceSupportAndNotify { position } => {
                let before = loaded(&next_cells, position)?;
                let source = (
                    position.0,
                    position
                        .1
                        .checked_add(1)
                        .ok_or(FluidError::CoordinateOverflow)?,
                    position.2,
                );
                let still = loaded(&next_cells, source)?;
                let flowing = still_to_flowing(still.id);
                if before.id != 1 || still.metadata != 0 || flowing.is_none() {
                    return Ok(FluidSeedResult {
                        cells: next_cells,
                        events,
                    });
                }
                let flowing = flowing.expect("checked above");
                edit_cell(
                    &mut next_cells,
                    position,
                    FluidBlock { id: 0, metadata: 0 },
                    &mut events,
                )?;
                events.push(FluidEvent::Neighbor { position, id: 0 });
                schedule_request(
                    source,
                    flowing,
                    self.world_time,
                    &mut next_queue,
                    &mut events,
                )?;
                edit_cell(
                    &mut next_cells,
                    source,
                    FluidBlock {
                        id: flowing,
                        metadata: 0,
                    },
                    &mut events,
                )?;
                schedule_request(
                    source,
                    flowing,
                    self.world_time,
                    &mut next_queue,
                    &mut events,
                )?;
            }
        }
        self.queue = next_queue;
        self.last_events = events.clone();
        Ok(FluidSeedResult {
            cells: next_cells,
            events,
        })
    }

    /// The other captured queue-seeding route: a horizontal solid edit next
    /// to a still source. The source block (water 9 or lava 11) selects the
    /// flowing id and therefore the native delay used when scheduling.
    pub fn edit_horizontal_solid_and_notify(
        &mut self,
        cells: BTreeMap<FluidPos, FluidCell>,
        position: FluidPos,
        source: FluidPos,
        place: bool,
    ) -> Result<FluidSeedResult, FluidError> {
        let mut next_queue = self.queue.clone();
        let mut next_cells = cells;
        let mut events = Vec::new();

        let dx = i64::from(position.0) - i64::from(source.0);
        let dz = i64::from(position.2) - i64::from(source.2);
        let before = loaded(&next_cells, position)?;
        let still = loaded(&next_cells, source)?;
        let Some(flowing) = still_to_flowing(still.id) else {
            return Ok(FluidSeedResult {
                cells: next_cells,
                events,
            });
        };
        let support = (
            source.0,
            source
                .1
                .checked_sub(1)
                .ok_or(FluidError::CoordinateOverflow)?,
            source.2,
        );
        if position.1 != source.1
            || dx.abs() + dz.abs() != 1
            || before.id != if place { 0 } else { 1 }
            || still.metadata != 0
            || loaded(&next_cells, support)?.id != 1
        {
            return Err(FluidError::InvalidState {
                position,
                id: before.id,
                metadata: before.metadata,
            });
        }
        let id = if place { 1 } else { 0 };
        edit_cell(
            &mut next_cells,
            position,
            FluidBlock { id, metadata: 0 },
            &mut events,
        )?;
        events.push(FluidEvent::Neighbor {
            position,
            id: i32::from(id),
        });
        schedule_request(
            source,
            flowing,
            self.world_time,
            &mut next_queue,
            &mut events,
        )?;
        edit_cell(
            &mut next_cells,
            source,
            FluidBlock {
                id: flowing,
                metadata: 0,
            },
            &mut events,
        )?;
        schedule_request(
            source,
            flowing,
            self.world_time,
            &mut next_queue,
            &mut events,
        )?;
        self.queue = next_queue;
        self.last_events = events.clone();
        Ok(FluidSeedResult {
            cells: next_cells,
            events,
        })
    }

    /// Processes one fixed simulation tick. Clock and queue commit together
    /// with the candidate transition; an error leaves all three unchanged.
    /// The entire due packet is ordered by the pure core transition.
    pub fn step(
        &mut self,
        cells: BTreeMap<FluidPos, FluidCell>,
    ) -> Result<FluidTickResult, FluidError> {
        let next_time = self
            .world_time
            .checked_add(1)
            .ok_or(FluidError::TimeOverflow)?;
        let loaded_chunks = cells
            .iter()
            .filter_map(|(position, cell)| match cell {
                FluidCell::Loaded(_) => Some((position.0 >> 4, position.2 >> 4)),
                FluidCell::Unloaded => None,
            })
            .collect::<BTreeSet<_>>();
        let snapshot = bounds_of(&cells);
        let mut result = transition_fluid_ticks(FluidTickInput {
            world_time: next_time,
            cells,
            queue: self.queue.clone(),
            trigger: TickTrigger::Pump,
            action: TickAction::None,
            direct: None,
            dimension: self.dimension,
            seed: RNG_SEED,
            loaded_chunks,
            snapshot,
            max_ticks: MAX_FLUID_TICKS,
        })?;
        // A processed packet may schedule a sooner due time than packets that
        // were already queued. The pure transition owns the rule; the runtime
        // only restores the due ordering contract for the next fixed step.
        result.queue_after.sort_by_key(|tick| tick.due_time);
        self.world_time = next_time;
        self.queue = result.queue_after.clone();
        self.accumulator = self.accumulator.saturating_sub(FLUID_TICK);
        self.last_events = result.events.clone();
        Ok(result)
    }

    /// Chunks whose fluid mesh may need rebuilding for a transition result.
    /// Only cells changed by the pure transition contribute; native metadata
    /// writes and block clears do not emit `Edit`, so the before/after cell
    /// snapshot is included. Callers intersect this with their disposable scene.
    #[must_use]
    pub fn dirty_chunks(
        result: &FluidTickResult,
        before: &BTreeMap<FluidPos, FluidCell>,
    ) -> BTreeSet<(i32, i32)> {
        let mut positions = changed_positions(&result.events);
        positions.extend(before.iter().filter_map(|(position, cell)| {
            (result.cells.get(position) != Some(cell)).then_some(*position)
        }));
        positions
            .into_iter()
            .map(|(x, _, z)| (x >> 4, z >> 4))
            .collect()
    }
}

fn loaded(
    cells: &BTreeMap<FluidPos, FluidCell>,
    position: FluidPos,
) -> Result<FluidBlock, FluidError> {
    match cells.get(&position) {
        Some(FluidCell::Loaded(block)) => Ok(*block),
        Some(FluidCell::Unloaded) => Err(FluidError::UnloadedCell(position)),
        None => Err(FluidError::UnspecifiedCell(position)),
    }
}

fn still_to_flowing(id: u8) -> Option<u8> {
    match id {
        beta_core::fluids::WATER_STILL => Some(beta_core::fluids::WATER_FLOW),
        beta_core::fluids::LAVA_STILL => Some(LAVA_FLOW),
        _ => None,
    }
}

fn edit_cell(
    cells: &mut BTreeMap<FluidPos, FluidCell>,
    position: FluidPos,
    after: FluidBlock,
    events: &mut Vec<FluidEvent>,
) -> Result<(), FluidError> {
    let before = loaded(cells, position)?;
    if before != after {
        cells.insert(position, FluidCell::Loaded(after));
        events.push(FluidEvent::Edit {
            position,
            before,
            after,
        });
    }
    Ok(())
}

/// `fd.c(x,y,z,id,delay)` with the delay taken from the pure fluids API
/// (`rp.e()`: 5 for water, 30 for lava). The queue is kept ascending by due
/// time with a stable sort, so equal-due packets retain request order.
fn schedule_request(
    position: FluidPos,
    id: u8,
    world_time: i64,
    queue: &mut Vec<FluidTick>,
    events: &mut Vec<FluidEvent>,
) -> Result<(), FluidError> {
    let delay = tick_delay(id);
    events.push(FluidEvent::Schedule {
        position,
        id,
        delay,
    });
    if delay <= 0 {
        return Ok(());
    }
    let due_time = world_time
        .checked_add(i64::from(delay))
        .ok_or(FluidError::TimeOverflow)?;
    if queue
        .iter()
        .any(|tick| tick.position == position && tick.id == id)
    {
        return Ok(());
    }
    if queue.len() >= MAX_FLUID_TICKS {
        return Err(FluidError::TickLimitExceeded {
            limit: MAX_FLUID_TICKS,
        });
    }
    queue.push(FluidTick {
        position,
        id,
        due_time,
    });
    queue.sort_by_key(|tick| tick.due_time);
    Ok(())
}

fn bounds_of(cells: &BTreeMap<FluidPos, FluidCell>) -> Bounds {
    let Some((&first, _)) = cells.iter().next() else {
        return Bounds {
            min_x: 0,
            max_x: -1,
            min_y: 0,
            max_y: -1,
            min_z: 0,
            max_z: -1,
        };
    };
    let mut bounds = Bounds {
        min_x: first.0,
        max_x: first.0,
        min_y: first.1,
        max_y: first.1,
        min_z: first.2,
        max_z: first.2,
    };
    for &(x, y, z) in cells.keys() {
        bounds.min_x = bounds.min_x.min(x);
        bounds.max_x = bounds.max_x.max(x);
        bounds.min_y = bounds.min_y.min(y);
        bounds.max_y = bounds.max_y.max(y);
        bounds.min_z = bounds.min_z.min(z);
        bounds.max_z = bounds.max_z.max(z);
    }
    bounds
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use beta_core::{
        chunk::{BlockData, ChunkData},
        fluids::{
            FluidBlock, FluidCell, FluidEvent, FluidTick, LAVA_FLOW, LAVA_STILL, WATER_FLOW,
            WATER_STILL,
        },
    };
    use beta_view::{MeshLimits, Scene, SceneBounds, SceneChunk};

    use super::{CapturedFluidSeedAction, FLUID_TICK, FluidRuntime, loaded, schedule_request};

    fn loaded_block(id: u8) -> FluidCell {
        FluidCell::Loaded(FluidBlock { id, metadata: 0 })
    }

    fn solid_cells() -> BTreeMap<(i32, i32, i32), FluidCell> {
        let mut cells = BTreeMap::new();
        for x in -1..=1 {
            for y in 63..=65 {
                for z in -1..=1 {
                    cells.insert((x, y, z), loaded_block(1));
                }
            }
        }
        cells
    }

    #[test]
    fn fixed_steps_are_repeatable_and_pause_does_not_advance_logical_time() {
        let mut split = FluidRuntime::default();
        split.accumulate(FLUID_TICK / 2);
        assert_eq!(split.ticks_due(), 0);
        split.accumulate(FLUID_TICK / 2);
        assert_eq!(split.ticks_due(), 1);
        let mut all = FluidRuntime::default();
        all.accumulate(FLUID_TICK);
        assert_eq!(
            split.step(BTreeMap::new()).unwrap(),
            all.step(BTreeMap::new()).unwrap()
        );
        assert_eq!(split.world_time(), 1);
        assert_eq!(split.ticks_due(), 0);
    }

    #[test]
    fn lava_uses_native_delay_thirty_and_water_five() {
        for (still, flowing, delay) in [(WATER_STILL, WATER_FLOW, 5), (LAVA_STILL, LAVA_FLOW, 30)] {
            let cells = BTreeMap::from([
                ((1, 64, 0), loaded_block(0)),
                ((0, 64, 0), loaded_block(still)),
                ((0, 63, 0), loaded_block(1)),
            ]);
            let mut runtime = FluidRuntime::default();
            let result = runtime
                .apply_captured_seed(
                    cells,
                    CapturedFluidSeedAction::PlaceAdjacentSolidAndNotify {
                        position: (1, 64, 0),
                    },
                )
                .unwrap();
            assert_eq!(result.cells[&(0, 64, 0)], loaded_block(flowing));
            let schedules: Vec<_> = result
                .events
                .iter()
                .filter_map(|event| match event {
                    FluidEvent::Schedule { id, delay, .. } => Some((*id, *delay)),
                    _ => None,
                })
                .collect();
            assert_eq!(schedules, vec![(flowing, delay), (flowing, delay)]);
            assert_eq!(runtime.queue().len(), 1);
            assert_eq!(runtime.queue()[0].id, flowing);
            assert_eq!(runtime.queue()[0].due_time, i64::from(delay));
        }
    }

    #[test]
    fn schedule_requests_keep_due_order_and_stable_same_time_order() {
        let mut queue = Vec::new();
        let mut events = Vec::new();
        for (x, id) in [(2, LAVA_FLOW), (0, WATER_FLOW), (1, LAVA_FLOW)] {
            schedule_request((x, 64, 0), id, 0, &mut queue, &mut events).unwrap();
        }
        assert_eq!(
            queue.iter().map(|tick| tick.due_time).collect::<Vec<_>>(),
            vec![5, 30, 30]
        );
        assert_eq!((queue[1].position.0, queue[2].position.0), (2, 1));
        assert_eq!(events.len(), 3);
    }

    #[test]
    fn step_consumes_the_entire_due_batch_in_order() {
        let mut runtime = FluidRuntime {
            queue: vec![
                FluidTick {
                    position: (1, 64, 0),
                    id: WATER_STILL,
                    due_time: 1,
                },
                FluidTick {
                    position: (0, 64, 0),
                    id: WATER_STILL,
                    due_time: 1,
                },
            ],
            ..FluidRuntime::default()
        };
        let cells = BTreeMap::from([
            ((0, 64, 0), loaded_block(WATER_STILL)),
            ((1, 64, 0), loaded_block(WATER_STILL)),
        ]);
        let result = runtime.step(cells).unwrap();
        assert!(result.queue_after.is_empty());
        assert!(runtime.queue().is_empty());
        assert_eq!(runtime.world_time(), 1);
    }

    #[test]
    fn step_restores_due_order_when_a_tick_schedules_a_sooner_packet() {
        let mut runtime = FluidRuntime {
            world_time: 9,
            queue: vec![
                FluidTick {
                    position: (0, 64, 0),
                    id: WATER_FLOW,
                    due_time: 10,
                },
                FluidTick {
                    position: (5, 64, 0),
                    id: LAVA_FLOW,
                    due_time: 30,
                },
            ],
            ..FluidRuntime::default()
        };
        let cells = BTreeMap::from([
            (
                (0, 64, 0),
                FluidCell::Loaded(FluidBlock {
                    id: WATER_FLOW,
                    metadata: 2,
                }),
            ),
            ((-1, 64, 0), loaded_block(WATER_STILL)),
            ((0, 63, 0), loaded_block(1)),
        ]);
        let result = runtime.step(cells).unwrap();
        let times: Vec<_> = result
            .queue_after
            .iter()
            .map(|tick| tick.due_time)
            .collect();
        assert!(times.windows(2).all(|pair| pair[0] <= pair[1]), "{times:?}");
        assert!(times.contains(&15), "{times:?}");
        assert_eq!(runtime.queue(), result.queue_after.as_slice());
    }

    #[test]
    fn unloaded_neighbors_are_explicit_and_failed_seeds_are_atomic() {
        let mut runtime = FluidRuntime {
            queue: vec![FluidTick {
                position: (0, 64, 0),
                id: WATER_FLOW,
                due_time: 1,
            }],
            ..FluidRuntime::default()
        };
        runtime.accumulate(FLUID_TICK);
        let before = runtime.clone();
        let cells = BTreeMap::from([((0, 64, 0), FluidCell::Unloaded)]);
        assert!(
            runtime
                .apply_captured_seed(
                    cells,
                    CapturedFluidSeedAction::PlaceFlowing {
                        position: (0, 64, 0),
                        id: WATER_FLOW,
                    },
                )
                .is_err()
        );
        assert_eq!(runtime, before);
        assert!(
            loaded(
                &BTreeMap::from([((0, 64, 0), FluidCell::Unloaded)]),
                (0, 64, 0)
            )
            .is_err()
        );

        let mut cells = solid_cells();
        cells.insert(
            (0, 64, 0),
            FluidCell::Loaded(FluidBlock {
                id: WATER_FLOW,
                metadata: 0,
            }),
        );
        cells.insert((0, 64, 2), FluidCell::Unloaded);
        let result = runtime.step(cells).unwrap();
        assert_eq!(result.cells[&(0, 64, 2)], FluidCell::Unloaded);
        assert!(!result.events.iter().any(|event| {
            matches!(event, FluidEvent::Edit { position, .. } if *position == (0, 64, 2))
        }));
        assert_ne!(result.cells[&(0, 64, 0)], FluidCell::Unloaded);
    }

    #[test]
    fn unsupported_seed_preserves_clock_queue_and_events() {
        let mut runtime = FluidRuntime {
            queue: vec![FluidTick {
                position: (0, 64, 0),
                id: WATER_FLOW,
                due_time: 1,
            }],
            ..FluidRuntime::default()
        };
        runtime.accumulate(FLUID_TICK);
        let before = runtime.clone();
        let cells = BTreeMap::from([((0, 64, 0), loaded_block(WATER_STILL))]);
        assert!(
            runtime
                .apply_captured_seed(
                    cells,
                    CapturedFluidSeedAction::PlaceFlowing {
                        position: (0, 64, 0),
                        id: WATER_FLOW,
                    },
                )
                .is_err()
        );
        assert_eq!(runtime, before);
    }

    #[test]
    fn flowing_block_changes_only_the_touched_chunk_fluid_mesh() {
        fn scene(cells: &BTreeMap<(i32, i32, i32), FluidCell>) -> Scene {
            let mut chunks = [
                (-1, -1),
                (-1, 0),
                (-1, 1),
                (0, -1),
                (0, 0),
                (0, 1),
                (1, -1),
                (1, 0),
                (1, 1),
            ]
            .into_iter()
            .map(|(x, z)| ((x, z), ChunkData::new()))
            .collect::<BTreeMap<_, _>>();
            for (&(x, y, z), cell) in cells {
                let Some(block) = cell.block() else {
                    continue;
                };
                if block.id == 0 {
                    continue;
                }
                let (cx, lx) = beta_core::chunk::split_block_coord(x);
                let (cz, lz) = beta_core::chunk::split_block_coord(z);
                chunks
                    .get_mut(&(cx, cz))
                    .expect("fixture cell is in a loaded chunk")
                    .set(
                        lx,
                        y as u8,
                        lz,
                        BlockData {
                            id: block.id,
                            metadata: block.metadata,
                            ..BlockData::default()
                        },
                    )
                    .unwrap();
            }
            Scene::new(
                SceneBounds::new(-1, -1, 3, 3).unwrap(),
                chunks
                    .into_iter()
                    .map(|((x, z), data)| SceneChunk { x, z, data })
                    .collect(),
                vec![],
            )
            .unwrap()
        }

        let mut cells = solid_cells();
        cells.insert(
            (0, 64, 0),
            FluidCell::Loaded(FluidBlock {
                id: WATER_FLOW,
                metadata: 3,
            }),
        );
        cells.insert((16, 64, 0), loaded_block(WATER_STILL));
        let before = scene(&cells);
        let before_touched = before
            .fluid_mesh_chunks(MeshLimits::default(), &[(0, 0)])
            .unwrap();
        let before_unrelated = before
            .fluid_mesh_chunks(MeshLimits::default(), &[(1, 0)])
            .unwrap();

        let mut runtime = FluidRuntime {
            world_time: 4,
            queue: vec![FluidTick {
                position: (0, 64, 0),
                id: WATER_FLOW,
                due_time: 5,
            }],
            ..FluidRuntime::default()
        };
        let result = runtime.step(cells.clone()).unwrap();
        assert_eq!(result.cells[&(0, 64, 0)], loaded_block(0));
        assert_eq!(
            FluidRuntime::dirty_chunks(&result, &cells),
            BTreeSet::from([(0, 0)])
        );
        let after = scene(&result.cells);
        assert_ne!(
            before_touched,
            after
                .fluid_mesh_chunks(MeshLimits::default(), &[(0, 0)])
                .unwrap()
        );
        assert_eq!(
            before_unrelated,
            after
                .fluid_mesh_chunks(MeshLimits::default(), &[(1, 0)])
                .unwrap()
        );
    }
}
