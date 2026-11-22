//! Focused, native-evidenced tests for the pure fluid transition.
//!
//! These are unit-level checks of atomicity, negative coordinates, duplicate
//! schedule requests and explicit unloaded cells. They are not acceptance
//! proof; byte-exact parity is checked by `tools/parity/run.py fluids-tick`.

use std::collections::{BTreeMap, BTreeSet};

use beta_core::fluids::{
    Bounds, DirectTick, FluidBlock, FluidCell, FluidError, FluidEvent, FluidPos, FluidTick,
    FluidTickInput, MAX_FLUID_CELLS, TickAction, TickTrigger, WATER_FLOW, WATER_STILL,
    transition_fluid_ticks,
};

fn bounds() -> Bounds {
    Bounds {
        min_x: -2,
        max_x: 2,
        min_y: 62,
        max_y: 65,
        min_z: -2,
        max_z: 2,
    }
}

fn loaded(id: u8, metadata: u8) -> FluidCell {
    FluidCell::Loaded(FluidBlock { id, metadata })
}

fn make_input(
    cells: BTreeMap<FluidPos, FluidCell>,
    queue: Vec<FluidTick>,
    trigger: TickTrigger,
    direct: Option<DirectTick>,
) -> FluidTickInput {
    let loaded_chunks = cells
        .iter()
        .filter_map(|(position, cell)| match cell {
            FluidCell::Loaded(block) if block.id != 0 => Some((position.0 >> 4, position.2 >> 4)),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    FluidTickInput {
        world_time: 0,
        cells,
        queue,
        trigger,
        action: TickAction::None,
        direct,
        dimension: 0,
        seed: 17_302,
        loaded_chunks,
        snapshot: bounds(),
        max_ticks: 64,
    }
}

fn empty_scene(center: FluidPos) -> BTreeMap<FluidPos, FluidCell> {
    let mut cells = BTreeMap::new();
    for y in center.1 - 1..=center.1 + 1 {
        for z in center.2 - 2..=center.2 + 2 {
            for x in center.0 - 2..=center.0 + 2 {
                cells.insert((x, y, z), loaded(0, 0));
            }
        }
    }
    cells
}

#[test]
fn water_flow_spreads_and_schedules_with_native_delay() {
    let mut cells = empty_scene((0, 64, 0));
    cells.insert((0, 64, 0), loaded(WATER_FLOW, 0));
    for (x, z) in [
        (-1, -1),
        (0, -1),
        (1, -1),
        (-1, 0),
        (1, 0),
        (-1, 1),
        (0, 1),
        (1, 1),
    ] {
        cells.insert((x, 63, z), loaded(1, 0));
    }
    let direct = DirectTick {
        trigger: TickTrigger::FlowTick,
        position: (0, 64, 0),
        id: WATER_FLOW,
    };
    let result = transition_fluid_ticks(make_input(
        cells,
        vec![],
        TickTrigger::FlowTick,
        Some(direct),
    ))
    .expect("flow tick");
    let edits: Vec<_> = result
        .events
        .iter()
        .filter_map(|event| match event {
            FluidEvent::Edit {
                position, after, ..
            } => Some((*position, *after)),
            _ => None,
        })
        .collect();
    assert!(edits.contains(&(
        (0, 64, 0),
        FluidBlock {
            id: WATER_STILL,
            metadata: 0
        }
    )));
    assert!(edits.contains(&(
        (0, 63, 0),
        FluidBlock {
            id: WATER_FLOW,
            metadata: 8
        }
    )));
    assert!(
        result
            .events
            .iter()
            .any(|event| matches!(event, FluidEvent::Schedule { delay: 5, .. }))
    );
}

#[test]
fn negative_coordinates_are_transitioned_exactly() {
    let center = (-17, 64, -33);
    let mut cells = empty_scene(center);
    cells.insert(center, loaded(WATER_FLOW, 0));
    cells.insert((-17, 63, -33), loaded(1, 0));
    let direct = DirectTick {
        trigger: TickTrigger::FlowTick,
        position: center,
        id: WATER_FLOW,
    };
    let result = transition_fluid_ticks(make_input(
        cells,
        vec![],
        TickTrigger::FlowTick,
        Some(direct),
    ))
    .expect("negative-coordinate flow tick");
    assert!(result.events.iter().any(|event| matches!(
        event,
        FluidEvent::Edit {
            position: (-18, 64, -33),
            after: FluidBlock { id: WATER_FLOW, .. },
            ..
        }
    )));
    assert!(result.events.iter().any(|event| matches!(
        event,
        FluidEvent::Neighbor {
            position: (-18, 64, -33),
            ..
        }
    )));
}

#[test]
fn duplicate_requests_leave_a_single_queue_entry() {
    let mut cells = empty_scene((0, 64, 0));
    cells.insert((0, 64, 0), loaded(WATER_FLOW, 0));
    for (x, z) in [
        (-1, -1),
        (0, -1),
        (1, -1),
        (-1, 0),
        (1, 0),
        (-1, 1),
        (0, 1),
        (1, 1),
    ] {
        cells.insert((x, 63, z), loaded(1, 0));
    }
    // The pump schedules the centre, the below cell and the centre again.
    let tick = FluidTick {
        position: (0, 64, 0),
        id: WATER_FLOW,
        due_time: 5,
    };
    let mut input = make_input(cells, vec![tick], TickTrigger::Pump, None);
    input.world_time = 6;
    let result = transition_fluid_ticks(input).expect("pump");
    let positions: Vec<_> = result
        .queue_after
        .iter()
        .map(|tick| tick.position)
        .collect();
    let unique: BTreeSet<_> = positions.iter().copied().collect();
    assert_eq!(
        positions.len(),
        unique.len(),
        "queue must not contain duplicate requests"
    );
    assert!(positions.contains(&(0, 64, 0)));
}

#[test]
fn unloaded_cells_fail_atomically() {
    let mut cells = empty_scene((0, 64, 0));
    cells.insert((0, 64, 0), FluidCell::Unloaded);
    let before = cells.clone();
    let direct = DirectTick {
        trigger: TickTrigger::FlowTick,
        position: (0, 64, 0),
        id: WATER_FLOW,
    };
    let input = make_input(cells, vec![], TickTrigger::FlowTick, Some(direct));
    let result = transition_fluid_ticks(input.clone());
    assert!(matches!(result, Err(FluidError::UnloadedCell((0, 64, 0)))));
    assert_eq!(input.cells, before, "input scene must not be mutated");
}

#[test]
fn invalid_limits_and_queue_order_are_rejected_before_transition() {
    let mut cells = empty_scene((0, 64, 0));
    cells.insert((0, 64, 0), loaded(WATER_FLOW, 0));
    let mut limited = make_input(cells.clone(), vec![], TickTrigger::Actions, None);
    limited.max_ticks = 0;
    assert_eq!(
        transition_fluid_ticks(limited).unwrap_err(),
        FluidError::InvalidLimit
    );

    let tick_late = FluidTick {
        position: (0, 64, 0),
        id: WATER_FLOW,
        due_time: 9,
    };
    let tick_early = FluidTick {
        position: (1, 64, 0),
        id: WATER_FLOW,
        due_time: 3,
    };
    let out_of_order = make_input(
        cells,
        vec![tick_late, tick_early],
        TickTrigger::Actions,
        None,
    );
    assert_eq!(
        transition_fluid_ticks(out_of_order).unwrap_err(),
        FluidError::InvalidQueueOrder
    );
}

#[test]
fn cell_limit_is_enforced() {
    let mut cells = BTreeMap::new();
    for x in 0..=MAX_FLUID_CELLS as i32 {
        cells.insert((x, 0, 0), loaded(0, 0));
    }
    let input = make_input(cells, vec![], TickTrigger::Actions, None);
    assert_eq!(
        transition_fluid_ticks(input).unwrap_err(),
        FluidError::CellLimitExceeded
    );
}
