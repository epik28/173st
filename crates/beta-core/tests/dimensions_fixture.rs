//! Focused, native-evidenced dimensions tests.
//!
//! The corpus replay checks all 28 frozen cases against the three
//! committed native sections through the probe adapter. These are
//! unit-level checks; byte-exact acceptance is
//! `tools/parity/run.py dimensions --strict` through
//! `crates/beta-core/examples/dimensions_probe.rs`.

#[allow(dead_code)]
#[path = "../examples/dimensions_probe.rs"]
mod dimensions_probe;

use std::collections::BTreeMap;

use beta_core::dimensions::portal::{
    PortalContactEntity, count_portal_cells, ignite_with_flint, portal_contact, try_activate_portal,
};
use beta_core::dimensions::transport::{
    BoatState, MinecartState, boat_damage, boat_tick, minecart_tick,
};
use beta_core::dimensions::travel::{
    TravelEntity, find_portal, make_portal, scale_travel, teleport_to_portal,
};
use beta_core::dimensions::{Grid, Pos, weather_sequence};
use beta_core::java_random::JavaRandom;
use beta_core::weather::WeatherState;

const INPUT: &str = include_str!("../../../tests/fixtures/dimensions/input.tsv");
const PORTAL: &str = include_str!("../../../tests/fixtures/dimensions/portal-native.tsv");
const TRANSPORT: &str = include_str!("../../../tests/fixtures/dimensions/transport-native.tsv");
const WEATHER: &str = include_str!("../../../tests/fixtures/dimensions/weather-multi-native.tsv");

fn frame(origin: Pos, along_x: bool) -> Grid {
    let mut grid: Grid = BTreeMap::new();
    for dy in 0..5 {
        for across in 0..4 {
            if dy == 0 || dy == 4 || across == 0 || across == 3 {
                let pos = if along_x {
                    (origin.0 + across, origin.1 + dy, origin.2)
                } else {
                    (origin.0, origin.1 + dy, origin.2 + across)
                };
                grid.insert(pos, (49, 0));
            }
        }
    }
    grid
}

#[test]
fn probe_reproduces_every_frozen_native_row_byte_for_byte() {
    let expected = format!("{PORTAL}{TRANSPORT}{WEATHER}");
    let output = dimensions_probe::run_probe(INPUT.as_bytes()).unwrap();
    assert_eq!(output, expected);
    assert_eq!(output.lines().count(), 121);
}

#[test]
fn missing_geometric_corner_activates_but_missing_side_writes_nothing() {
    let origin = (4, 64, 8);
    let mut cornered = frame(origin, true);
    cornered.remove(&(4, 68, 8));
    cornered.insert((5, 65, 8), (51, 0));
    let outcome = try_activate_portal(&mut cornered, 5, 65, 8).unwrap();
    assert!(outcome.activated);
    assert_eq!(count_portal_cells(&cornered, origin, true), 6);

    let mut broken = frame(origin, true);
    broken.remove(&(4, 66, 8));
    broken.insert((5, 65, 8), (51, 0));
    let before = broken.clone();
    let outcome = try_activate_portal(&mut broken, 5, 65, 8).unwrap();
    assert!(!outcome.activated);
    assert!(outcome.events.is_empty());
    assert_eq!(broken, before);
}

#[test]
fn invalid_portal_centre_is_rejected_without_writes() {
    let mut grid = frame((4, 64, 8), true);
    let before = grid.clone();
    assert!(try_activate_portal(&mut grid, 5, 200, 8).is_err());
    assert_eq!(grid, before);
}

#[test]
fn ignite_without_bottom_support_removes_the_fire() {
    let origin = (4, 64, 8);
    let mut grid = frame(origin, true);
    grid.remove(&(5, 64, 8));
    let mut rng = JavaRandom::new(1042);
    let outcome = ignite_with_flint(&mut grid, (5, 64, 8), 1, &mut rng).unwrap();
    assert!(outcome.result);
    assert!(!outcome.activated);
    assert_eq!(grid.get(&(5, 65, 8)), None);
    assert_eq!(count_portal_cells(&grid, origin, true), 0);
}

#[test]
fn scale_travel_uses_the_bytecode_eightfold_rule() {
    let scaled = scale_travel([80.5, 64.0, -40.5], 0, -1).unwrap();
    assert_eq!(scaled[0].to_bits(), 0x4024_2000_0000_0000);
    assert_eq!(scaled[1].to_bits(), 64.0_f64.to_bits());
    assert_eq!(scaled[2].to_bits(), (-5.0625_f64).to_bits());
    let back = scale_travel(scaled, -1, 0).unwrap();
    assert_eq!(back, [80.5, 64.0, -40.5]);
    assert!(scale_travel([0.0; 3], 0, 0).is_err());
    assert!(scale_travel([0.0; 3], 0, 1).is_err());
    assert!(scale_travel([f64::NAN; 3], 0, -1).is_err());
}

#[test]
fn find_and_teleport_to_existing_portal_match_the_fixture_cell() {
    let origin = (9, 63, -6);
    let mut grid = frame(origin, true);
    for dy in 1..=3 {
        for dx in 1..=2 {
            grid.insert((origin.0 + dx, origin.1 + dy, origin.2), (90, 0));
        }
    }
    assert_eq!(
        find_portal(&grid, [10.0625, 64.0, -5.0625]).unwrap(),
        Some((10, 64, -6))
    );
    let mut entity = TravelEntity::player([10.0625, 64.0, -5.0625], 30.5, 12.25).unwrap();
    assert!(teleport_to_portal(&grid, &mut entity).unwrap());
    assert_eq!(entity.position[0].to_bits(), 0x4026_0000_0000_0000);
    assert_eq!(entity.position[1].to_bits(), 0x4050_9333_3300_0000);
    assert_eq!(entity.position[2].to_bits(), 0xc016_0000_0000_0000);
    assert_eq!(entity.pitch.to_bits(), 0);
    assert_eq!(entity.motion, [0.0; 3]);
}

#[test]
fn make_portal_on_a_stone_floor_builds_six_portal_cells() {
    let mut grid: Grid = BTreeMap::new();
    for x in 0..16 {
        for z in 0..16 {
            for y in 0..64 {
                grid.insert((x, y, z), (1, 0));
            }
        }
    }
    let entity = TravelEntity::player([8.5, 64.0, 8.5], 0.0, 0.0).unwrap();
    let mut rng = JavaRandom::new(45);
    let outcome = make_portal(&mut grid, &entity, &mut rng).unwrap();
    assert_eq!(
        outcome
            .events
            .iter()
            .filter(|event| matches!(
                event,
                beta_core::dimensions::portal::PortalEvent::Set { .. }
            ))
            .count(),
        80
    );
    assert_eq!(grid.values().filter(|cell| cell.0 == 90).count(), 6);
}

#[test]
fn portal_contact_matches_both_native_branches() {
    let mut entity = PortalContactEntity {
        time_in_portal: 5,
        in_portal: false,
        riding: false,
        ridden: false,
    };
    let outcome = portal_contact(&mut entity, (5, 65, 8)).unwrap();
    assert_eq!(outcome.time_in_portal, 10);
    assert!(!outcome.in_portal);
    let mut entity = PortalContactEntity {
        time_in_portal: 0,
        in_portal: false,
        riding: false,
        ridden: false,
    };
    let outcome = portal_contact(&mut entity, (5, 65, 8)).unwrap();
    assert_eq!(outcome.time_in_portal, 0);
    assert!(outcome.in_portal);
}

#[test]
fn boat_damage_at_one_hundred_drops_wood_and_sticks_and_ejects() {
    let mut boat = BoatState::new(
        [8.5, 64.3, 8.5],
        [0.0; 3],
        Some([0.0; 3]),
        JavaRandom::new(53),
    )
    .unwrap();
    let outcome = boat_damage(&mut boat, 5);
    assert!(outcome.result);
    assert_eq!(boat.damage(), 50);
    assert_eq!(boat.hurt_timer(), 10);
    assert_eq!(boat.damage_sign(), -1);
    assert!(boat.dead());
    assert!(!boat.rider_present());
    let ids: Vec<u16> = outcome.drops.iter().map(|drop| drop.item_id).collect();
    assert_eq!(ids, [5, 5, 5, 280, 280]);
}

#[test]
fn boat_tick_rejects_lava_scenes_without_mutating() {
    let mut grid: Grid = BTreeMap::new();
    for x in 0..16 {
        for z in 0..16 {
            grid.insert((x, 63, z), (10, 0));
            grid.insert((x, 64, z), (10, 0));
        }
    }
    let mut boat =
        BoatState::new([8.5, 64.5, 8.5], [0.1, 0.0, 0.0], None, JavaRandom::new(53)).unwrap();
    let before = boat.clone();
    assert!(boat_tick(&grid, &mut boat).is_err());
    assert_eq!(boat, before);
}

#[test]
fn minecart_first_rail_tick_matches_the_fixture_bits() {
    let mut grid: Grid = BTreeMap::new();
    for x in 0..16 {
        grid.insert((x, 63, 8), (1, 0));
        grid.insert((x, 64, 8), (66, 1));
    }
    let mut cart = MinecartState::new(
        [8.5, 65.0, 8.5],
        [0.1, 0.0, 0.0],
        0,
        None,
        JavaRandom::new(63),
    )
    .unwrap();
    minecart_tick(&grid, &mut cart).unwrap();
    assert_eq!(cart.position()[0].to_bits(), 0x4021_3333_3333_3333);
    assert_eq!(cart.position()[1].to_bits(), 0x4050_2000_0000_0000);
    assert_eq!(cart.motion()[0].to_bits(), 0x3fb8_9374_b333_3334);
    assert_eq!(cart.motion()[1].to_bits(), 0x8000_0000_0000_0000);
}

#[test]
fn powered_rail_tick_is_rejected_without_mutating_the_cart() {
    let mut grid: Grid = BTreeMap::new();
    for x in 0..16 {
        grid.insert((x, 63, 8), (1, 0));
        grid.insert((x, 64, 8), (27, 1));
    }
    let mut cart = MinecartState::new(
        [8.5, 65.0, 8.5],
        [0.1, 0.0, 0.0],
        0,
        None,
        JavaRandom::new(63),
    )
    .unwrap();
    let before = cart.clone();
    assert!(minecart_tick(&grid, &mut cart).is_err());
    assert_eq!(cart, before);
}

#[test]
fn nether_weather_sequence_leaves_state_and_rng_untouched() {
    let mut initial = WeatherState::from_level_data(1, false, 1, false);
    initial.rain = 0.2;
    initial.thunder = 0.99;
    initial.flash_time = 2;
    let (snapshots, mut rng) = weather_sequence(initial, 42, false, 3).unwrap();
    assert_eq!(snapshots.len(), 3);
    for snapshot in &snapshots {
        assert_eq!(snapshot.rain.to_bits(), 0.2_f32.to_bits());
        assert_eq!(snapshot.thunder.to_bits(), 0.99_f32.to_bits());
        assert_eq!(snapshot.previous_rain.to_bits(), 0);
        assert_eq!(snapshot.flash_time, 2);
    }
    assert_eq!(rng.next_int(), JavaRandom::new(42).next_int());
}
