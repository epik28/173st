//! REDSTONE-001-A03 focused viewer-runtime tests over a synthetic
//! in-memory `BlockScene`. These exercise the accepted core redstone
//! runtime through the viewer adapter (clone/commit publication,
//! 50 ms pump, click routing, plate polling); they are component
//! tests, not a native-parity claim — that evidence is the frozen
//! C01 fixtures replayed by the core probe (A01/A02).

#[path = "../src/redstone_runtime.rs"]
#[allow(dead_code)]
mod redstone_runtime;

use std::collections::BTreeMap;
use std::time::Duration;

use beta_core::block::{BlockScene, BlockSceneBounds, BlockSceneChunk};
use beta_core::chunk::{BlockData, ChunkData, split_block_coord};
use beta_core::geometry::Aabb;
use beta_core::redstone::{ItemStackCore, RedstoneEvent};
use redstone_runtime::{Position, RedstoneOutcome, ViewerRedstoneRuntime};

/// Build a 3x3-chunk scene (chunks -1..=1) from `(x, y, z, id, meta)`.
fn build_scene(cells: &[(i32, i32, i32, u8, u8)]) -> BlockScene {
    let mut chunks: BTreeMap<(i32, i32), ChunkData> = BTreeMap::new();
    for cx in -1..=1 {
        for cz in -1..=1 {
            chunks.insert((cx, cz), ChunkData::new());
        }
    }
    for &(x, y, z, id, meta) in cells {
        let (cx, lx) = split_block_coord(x);
        let (cz, lz) = split_block_coord(z);
        chunks
            .get_mut(&(cx, cz))
            .expect("fixture cell in a loaded chunk")
            .set(
                lx,
                y as u8,
                lz,
                BlockData {
                    id,
                    metadata: meta,
                    ..BlockData::default()
                },
            )
            .unwrap();
    }
    BlockScene::new(
        BlockSceneBounds::new(-1, -1, 3, 3).unwrap(),
        chunks
            .into_iter()
            .map(|((x, z), data)| BlockSceneChunk { x, z, data })
            .collect(),
    )
    .unwrap()
}

fn at(scene: &BlockScene, position: Position) -> (u8, u8) {
    let block = scene
        .block(position.0, position.1, position.2)
        .unwrap()
        .expect("fixture cell loaded");
    (block.id, block.metadata)
}

fn publish(scene: &mut BlockScene, outcome: RedstoneOutcome) -> RedstoneOutcome {
    *scene = outcome.scene.clone();
    outcome
}

fn tick(
    runtime: &mut ViewerRedstoneRuntime,
    scene: &mut BlockScene,
    player: Option<Aabb>,
) -> RedstoneOutcome {
    let outcome = runtime.tick(scene, player).unwrap();
    publish(scene, outcome)
}

fn activate(
    runtime: &mut ViewerRedstoneRuntime,
    scene: &mut BlockScene,
    position: Position,
) -> RedstoneOutcome {
    let outcome = runtime.activate(scene, position, None).unwrap();
    publish(scene, outcome)
}

fn player_on_plate(x: i32, y: i32, z: i32) -> Aabb {
    Aabb::new(
        [f64::from(x) + 0.3, f64::from(y) + 0.1, f64::from(z) + 0.3],
        [f64::from(x) + 0.9, f64::from(y) + 1.9, f64::from(z) + 0.9],
    )
}

fn player_far_away() -> Aabb {
    Aabb::new([100.0, 64.0, 100.0], [100.6, 65.8, 100.6])
}

#[test]
fn fifty_ms_accumulator_and_button_pulse_tick_order() {
    // Fixture-shaped button scene: west stone support, button meta 1,
    // wire east on stone.
    let mut scene = build_scene(&[
        (-1, 63, 0, 1, 0),
        (0, 63, 0, 1, 0),
        (1, 63, 0, 1, 0),
        (-1, 64, 0, 1, 0),
        (0, 64, 0, 77, 1),
        (1, 64, 0, 55, 0),
    ]);
    let mut runtime = ViewerRedstoneRuntime::new(4630);

    // The 50 ms cadence gates pumping: 49 ms accumulates no step.
    runtime.accumulate(Duration::from_millis(49));
    assert_eq!(runtime.ticks_due(), 0);
    runtime.accumulate(Duration::from_millis(1));
    assert_eq!(runtime.ticks_due(), 1, "one 50 ms step is due");

    let outcome = activate(&mut runtime, &mut scene, (0, 64, 0));
    assert!(outcome.handled);
    assert_eq!(at(&scene, (0, 64, 0)), (77, 9), "button pressed bit set");
    assert_eq!(at(&scene, (1, 64, 0)).1, 15, "wire powered by button");
    assert_eq!(runtime.pending(), 1, "pulse scheduled");
    assert_eq!(runtime.ticks_due(), 1, "clicks do not consume the clock");

    // Clicking again while pressed is a handled no-op (no duplicate).
    let outcome = activate(&mut runtime, &mut scene, (0, 64, 0));
    assert!(outcome.handled);
    assert_eq!(at(&scene, (0, 64, 0)), (77, 9));
    assert_eq!(runtime.pending(), 1);

    // First pumped step consumes the accumulator.
    let _ = tick(&mut runtime, &mut scene, None);
    assert_eq!(runtime.ticks_due(), 0);
    assert_eq!(runtime.world_time(), 1);

    // Pump times 1..=19 keep the pulse; the due entry at time 20
    // expires it during that pump, before time advances to 21.
    for _ in 0..19 {
        let _ = tick(&mut runtime, &mut scene, None);
    }
    assert_eq!(runtime.world_time(), 20);
    assert_eq!(
        at(&scene, (0, 64, 0)),
        (77, 9),
        "still pressed at t=19 pump"
    );
    let outcome = tick(&mut runtime, &mut scene, None);
    assert_eq!(outcome.world_time, 21, "pump at t=20 ran, then time++");
    assert_eq!(at(&scene, (0, 64, 0)), (77, 1), "pulse expired at t=20");
    assert_eq!(at(&scene, (1, 64, 0)).1, 0, "wire released");
}

#[test]
fn lever_toggles_wire_power() {
    let mut scene = build_scene(&[
        (-2, 63, 0, 1, 0),
        (-1, 63, 0, 1, 0),
        (0, 63, 0, 1, 0),
        (1, 63, 0, 1, 0),
        (-2, 64, 0, 69, 5),
        (-1, 64, 0, 55, 0),
        (0, 64, 0, 55, 0),
        (1, 64, 0, 55, 0),
    ]);
    let mut runtime = ViewerRedstoneRuntime::new(4242);

    let outcome = activate(&mut runtime, &mut scene, (-2, 64, 0));
    assert!(outcome.handled);
    assert_eq!(at(&scene, (-2, 64, 0)), (69, 13), "lever on");
    assert_eq!(at(&scene, (-1, 64, 0)).1, 15);
    assert_eq!(at(&scene, (0, 64, 0)).1, 14);
    assert_eq!(at(&scene, (1, 64, 0)).1, 13);
    assert!(
        outcome.changed.contains(&(-1, 64, 0)),
        "wire write is in the publication set"
    );

    let _ = activate(&mut runtime, &mut scene, (-2, 64, 0));
    assert_eq!(at(&scene, (-2, 64, 0)), (69, 5), "lever off");
    assert_eq!(at(&scene, (-1, 64, 0)).1, 0);
    assert_eq!(at(&scene, (1, 64, 0)).1, 0);
}

#[test]
fn torch_inverts_with_delay_two_and_reports_id_change_for_relight() {
    // Stone support block, torch (76, meta 1 = west support) on its
    // east face, lever (meta 4) mounted on the stone's north face.
    let mut scene = build_scene(&[(0, 64, 0, 1, 0), (1, 64, 0, 76, 1), (0, 64, -1, 69, 4)]);
    let mut runtime = ViewerRedstoneRuntime::new(4436);

    let _ = activate(&mut runtime, &mut scene, (0, 64, -1));
    assert_eq!(at(&scene, (0, 64, -1)), (69, 12), "lever on");

    // Delay is exactly 2: pumps at t=0 and t=1 leave the torch on.
    let _ = tick(&mut runtime, &mut scene, None);
    let _ = tick(&mut runtime, &mut scene, None);
    assert_eq!(at(&scene, (1, 64, 0)).0, 76, "not yet inverted at t=1");
    let outcome = tick(&mut runtime, &mut scene, None);
    assert_eq!(at(&scene, (1, 64, 0)).0, 75, "inverted by the t=2 pump");
    assert!(
        outcome.changed.contains(&(1, 64, 0)),
        "76->75 id change must be published so main relights the cell \
         (emission 7 -> 0); changed={:?}",
        outcome.changed
    );

    // Lever off: the torch comes back on after the same delay (the
    // turn-on schedule was created at the flip, so it fires at the
    // t=4 pump, matching the C01 torch-inversion fixture).
    let _ = activate(&mut runtime, &mut scene, (0, 64, -1));
    let _ = tick(&mut runtime, &mut scene, None);
    assert_eq!(at(&scene, (1, 64, 0)).0, 75, "still off at the t=3 pump");
    let _ = tick(&mut runtime, &mut scene, None);
    assert_eq!(
        at(&scene, (1, 64, 0)).0,
        76,
        "torch on again at the t=4 pump"
    );
}

#[test]
fn repeater_delay_two_and_delay_cycle() {
    let cells: &[(i32, i32, i32, u8, u8)] = &[
        (0, 63, -1, 1, 0),
        (0, 63, 0, 1, 0),
        (0, 63, 1, 1, 0),
        (0, 63, 2, 1, 0),
        (0, 63, 3, 1, 0),
        (0, 64, 0, 93, 0),
        (0, 64, 1, 55, 0),
        (0, 64, 2, 55, 0),
        (0, 64, 3, 69, 5),
        (0, 64, -1, 55, 0),
    ];

    // Delay 2 (meta delay bits 0): output wire powers at the t=2 pump.
    let mut scene = build_scene(cells);
    let mut runtime = ViewerRedstoneRuntime::new(4533);
    let _ = activate(&mut runtime, &mut scene, (0, 64, 3));
    let _ = tick(&mut runtime, &mut scene, None);
    let _ = tick(&mut runtime, &mut scene, None);
    assert_eq!(at(&scene, (0, 64, 0)).0, 93, "repeater still off at t=1");
    assert_eq!(at(&scene, (0, 64, -1)).1, 0);
    let _ = tick(&mut runtime, &mut scene, None);
    assert_eq!(at(&scene, (0, 64, 0)).0, 94, "repeater on at t=2 pump");
    assert_eq!(at(&scene, (0, 64, -1)).1, 15, "output wire powered");

    // Clicking the repeater cycles its delay bits 0 -> 1 (delay 4).
    let mut scene = build_scene(cells);
    let mut runtime = ViewerRedstoneRuntime::new(4533);
    let outcome = activate(&mut runtime, &mut scene, (0, 64, 0));
    assert!(outcome.handled);
    assert_eq!(at(&scene, (0, 64, 0)), (93, 4), "delay bits cycled to 1");
    let _ = activate(&mut runtime, &mut scene, (0, 64, 3));
    for _ in 0..4 {
        let _ = tick(&mut runtime, &mut scene, None);
    }
    assert_eq!(at(&scene, (0, 64, 0)).0, 93, "still off before t=4 pump");
    let _ = tick(&mut runtime, &mut scene, None);
    assert_eq!(at(&scene, (0, 64, 0)).0, 94, "on at the t=4 pump (delay 4)");
}

#[test]
fn wooden_plate_player_presses_and_releases() {
    let mut scene = build_scene(&[
        (0, 63, 0, 1, 0),
        (1, 63, 0, 1, 0),
        (0, 64, 0, 72, 0),
        (1, 64, 0, 55, 0),
    ]);
    let mut runtime = ViewerRedstoneRuntime::new(4727);
    let player = player_on_plate(0, 64, 0);

    let _ = tick(&mut runtime, &mut scene, Some(player));
    assert_eq!(at(&scene, (0, 64, 0)), (72, 1), "wood plate pressed");
    assert_eq!(at(&scene, (1, 64, 0)).1, 15, "wire powered by plate");

    // Player leaves: the plate stays pressed until its scheduled
    // 20-tick update re-queries presence and finds nobody.
    let _ = tick(&mut runtime, &mut scene, Some(player_far_away()));
    assert_eq!(
        at(&scene, (0, 64, 0)),
        (72, 1),
        "release is scheduled, not instant"
    );
    for _ in 0..25 {
        let _ = tick(&mut runtime, &mut scene, Some(player_far_away()));
    }
    assert_eq!(at(&scene, (0, 64, 0)), (72, 0), "plate released");
    assert_eq!(at(&scene, (1, 64, 0)).1, 0, "wire released");
}

#[test]
fn stone_plate_rejects_the_player() {
    // Native stone plates query mobs only; with no mob/any query in
    // the viewer the player can never press one.
    let mut scene = build_scene(&[
        (0, 63, 0, 1, 0),
        (1, 63, 0, 1, 0),
        (0, 64, 0, 70, 0),
        (1, 64, 0, 55, 0),
    ]);
    let mut runtime = ViewerRedstoneRuntime::new(4921);
    let player = player_on_plate(0, 64, 0);
    for _ in 0..3 {
        let _ = tick(&mut runtime, &mut scene, Some(player));
    }
    assert_eq!(at(&scene, (0, 64, 0)), (70, 0), "stone plate unpressed");
    assert_eq!(at(&scene, (1, 64, 0)).1, 0, "wire never powered");
}

fn door_scene(door_id: u8) -> BlockScene {
    build_scene(&[
        (0, 63, 0, 1, 0),
        (1, 63, 0, 1, 0),
        (0, 64, 0, door_id, 1),
        (0, 65, 0, door_id, 9),
        (1, 64, 0, 69, 5),
    ])
}

#[test]
fn door_power_takes_precedence_over_click_at_next_neighbor_change() {
    let mut scene = door_scene(64);
    let mut runtime = ViewerRedstoneRuntime::new(7);

    // Lever on: power opens both halves through the runtime notify.
    let _ = activate(&mut runtime, &mut scene, (1, 64, 0));
    assert_eq!(at(&scene, (0, 64, 0)), (64, 5), "powered open (lower)");
    assert_eq!(at(&scene, (0, 65, 0)), (64, 13), "powered open (upper)");

    // Click toggles the wooden door shut even while powered (core
    // `le.a` behavior, routed through the runtime click).
    let outcome = activate(&mut runtime, &mut scene, (0, 64, 0));
    assert!(outcome.handled);
    assert_eq!(at(&scene, (0, 64, 0)), (64, 1), "click closed it");

    // The next neighbour change from the still-on lever reasserts
    // power: the door reopens without another click.
    let outcome = runtime
        .notify_neighbors(&scene, (1, 64, 0), 69, None)
        .unwrap();
    let _ = publish(&mut scene, outcome);
    assert_eq!(at(&scene, (0, 64, 0)), (64, 5), "power reopens (lower)");
    assert_eq!(at(&scene, (0, 65, 0)), (64, 13), "power reopens (upper)");
}

#[test]
fn iron_door_click_is_handled_noop_and_power_opens_it() {
    let mut scene = door_scene(71);
    let mut runtime = ViewerRedstoneRuntime::new(11);

    let outcome = activate(&mut runtime, &mut scene, (0, 64, 0));
    assert!(outcome.handled, "iron door click is handled, not an error");
    assert!(
        outcome.changed.is_empty(),
        "iron door click changes nothing: {:?}",
        outcome.changed
    );
    assert_eq!(at(&scene, (0, 64, 0)), (71, 1));
    assert_eq!(at(&scene, (0, 65, 0)), (71, 9));

    let _ = activate(&mut runtime, &mut scene, (1, 64, 0));
    assert_eq!(at(&scene, (0, 64, 0)), (71, 5), "powered open (lower)");
    assert_eq!(at(&scene, (0, 65, 0)), (71, 13), "powered open (upper)");
}

#[test]
fn piston_extend_dispatches_block_event_and_moves_the_block() {
    let mut scene = build_scene(&[
        (-1, 63, 0, 1, 0),
        (0, 63, 0, 1, 0),
        (1, 63, 0, 1, 0),
        (2, 63, 0, 1, 0),
        (0, 64, 0, 33, 5),
        (1, 64, 0, 1, 0),
        (-1, 64, 0, 69, 5),
    ]);
    let mut runtime = ViewerRedstoneRuntime::new(5503);

    let outcome = activate(&mut runtime, &mut scene, (-1, 64, 0));
    assert!(
        outcome.events.iter().any(|event| matches!(
            event,
            RedstoneEvent::BlockEvent {
                x: 0,
                y: 64,
                z: 0,
                a: 0,
                b: 5
            }
        )),
        "extend blockEvent (0,dir=5) must dispatch: {:?}",
        outcome.events
    );
    assert_eq!(at(&scene, (0, 64, 0)), (33, 13), "piston extended meta");
    assert_eq!(at(&scene, (1, 64, 0)).0, 36, "piston head cell");
    assert_eq!(
        at(&scene, (2, 64, 0)).0,
        36,
        "pushed cell becomes a head carrying the uk tile"
    );
    assert!(
        runtime.piston_tile((1, 64, 0)).is_some(),
        "uk tile stored in the adapter side table"
    );

    let outcome = activate(&mut runtime, &mut scene, (-1, 64, 0));
    assert!(
        outcome.events.iter().any(|event| matches!(
            event,
            RedstoneEvent::BlockEvent {
                x: 0,
                y: 64,
                z: 0,
                a: 1,
                b: 5
            }
        )),
        "retract blockEvent (1,dir=5) must dispatch: {:?}",
        outcome.events
    );
}

#[test]
fn dispenser_fires_arrow_after_delay_four_and_decrements_slot() {
    let mut scene = build_scene(&[
        (0, 64, 0, 23, 5),
        (0, 63, 0, 1, 0),
        (0, 64, 1, 69, 5),
        (0, 63, 1, 1, 0),
    ]);
    let mut runtime = ViewerRedstoneRuntime::new(5988);
    let mut items = [None; 9];
    items[0] = Some(ItemStackCore::new(262, 2, 0));
    runtime.set_dispenser_items((0, 64, 0), items);

    let _ = activate(&mut runtime, &mut scene, (0, 64, 1));
    let entries = runtime.queue_entries();
    assert_eq!(entries.len(), 1, "dispenser scheduled once: {entries:?}");
    assert_eq!((entries[0].id, entries[0].due), (23, 4));

    // Pumps at t=0..3 fire nothing yet.
    for _ in 0..4 {
        let outcome = tick(&mut runtime, &mut scene, None);
        assert!(outcome.spawns.is_empty(), "nothing before t=4 pump");
    }
    assert_eq!(
        runtime.dispenser_items((0, 64, 0))[0].map(|stack| stack.count),
        Some(2)
    );

    let outcome = tick(&mut runtime, &mut scene, None);
    assert_eq!(outcome.spawns.len(), 1, "one spawn record at t=4");
    let spawn = &outcome.spawns[0];
    assert_eq!(spawn.class_name, "sl", "arrow entity class");
    assert_eq!(spawn.item, None);
    assert!(
        (spawn.position.0 - 1.1).abs() < 1e-9
            && (spawn.position.1 - 64.5).abs() < 1e-9
            && (spawn.position.2 - 0.5).abs() < 1e-9,
        "east-facing spawn position: {:?}",
        spawn.position
    );
    assert!(
        outcome.events.iter().any(|event| matches!(
            event,
            RedstoneEvent::BlockFx {
                id: 1002,
                x: 0,
                y: 64,
                z: 0,
                param: 0
            }
        )),
        "projectile blockfx must dispatch: {:?}",
        outcome.events
    );
    assert_eq!(
        runtime.dispenser_items((0, 64, 0))[0],
        Some(ItemStackCore::new(262, 1, 0)),
        "slot decremented 2 -> 1"
    );
}

#[test]
fn failed_transaction_publishes_nothing_and_restores_the_runtime() {
    let mut scene = build_scene(&[
        (-2, 63, 0, 1, 0),
        (-1, 63, 0, 1, 0),
        (0, 63, 0, 1, 0),
        (-2, 64, 0, 69, 5),
        (-1, 64, 0, 55, 0),
        (0, 64, 0, 55, 0),
    ]);
    let mut runtime = ViewerRedstoneRuntime::new(4242);
    let _ = tick(&mut runtime, &mut scene, None);
    assert_eq!(runtime.world_time(), 1);
    let queue_before: Vec<_> = runtime
        .queue_entries()
        .into_iter()
        .map(|entry| (entry.x, entry.y, entry.z, entry.id, entry.due))
        .collect();

    // Lever meta write (1st) succeeds in the clone; the wire meta
    // write (2nd) fails. Nothing may reach the published scene.
    runtime.set_fail_after_writes(Some(2));
    let error = runtime.activate(&scene, (-2, 64, 0), None).unwrap_err();
    assert!(
        error.to_string().contains("injected"),
        "injected failure surfaces: {error}"
    );
    assert_eq!(
        at(&scene, (-2, 64, 0)),
        (69, 5),
        "published lever unchanged"
    );
    assert_eq!(at(&scene, (-1, 64, 0)).1, 0, "published wire unchanged");
    assert_eq!(runtime.world_time(), 1, "world time restored");
    let queue_after: Vec<_> = runtime
        .queue_entries()
        .into_iter()
        .map(|entry| (entry.x, entry.y, entry.z, entry.id, entry.due))
        .collect();
    assert_eq!(queue_after, queue_before, "queue restored");

    // The runtime stays usable: with the fault cleared the same
    // click succeeds against the restored state.
    runtime.set_fail_after_writes(None);
    let _ = activate(&mut runtime, &mut scene, (-2, 64, 0));
    assert_eq!(at(&scene, (-2, 64, 0)), (69, 13));
    assert_eq!(at(&scene, (-1, 64, 0)).1, 15);
}

#[test]
fn plate_box_matches_the_core_query_box() {
    let player = player_on_plate(0, 64, 0);
    assert!(player.intersects(redstone_runtime::plate_box(0, 64, 0)));
    assert!(!player_far_away().intersects(redstone_runtime::plate_box(0, 64, 0)));
    // Exactly touching the plate-box face is not an intersection
    // (native strict Aabb test).
    let beside = Aabb::new([0.875, 64.0, 0.3], [1.5, 65.8, 0.9]);
    assert!(!beside.intersects(redstone_runtime::plate_box(0, 64, 0)));
}
