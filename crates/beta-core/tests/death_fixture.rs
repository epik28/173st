//! Focused, native-evidenced death/respawn tests.
//!
//! The corpus replay checks all 30 frozen cases / 579 data rows against
//! `tests/fixtures/death_respawn/native.tsv` through the probe adapter.
//! These are unit-level checks; byte-exact acceptance is
//! `tools/parity/run.py death-respawn --strict` through
//! `crates/beta-core/examples/death_probe.rs`.

#[allow(dead_code)]
#[path = "../examples/death_probe.rs"]
mod death_probe;

use beta_core::death::{
    Attacker, DeathEvent, DeathSession, DeathWorld, PlayerInit, PlayerState, Screen,
    click_respawn_button, damage_player, drop_equipment, respawn, tick_player, transition_screen,
};
use beta_core::items::ItemStack;

const INPUT: &str = include_str!("../../../tests/fixtures/death_respawn/input.tsv");
const NATIVE: &str = include_str!("../../../tests/fixtures/death_respawn/native.tsv");

fn stack(id: u16, count: u8, damage: u16) -> ItemStack {
    ItemStack::from_native_fields(id, count, damage).unwrap()
}

fn init(health: i32) -> PlayerInit {
    PlayerInit {
        health,
        max_health: 20,
        hurt_resistant: 0,
        last_damage: 0,
        hurt_time: 0,
        attack_time: 0,
        death_time: 0,
        armor: [None; 4],
        inventory: [None; 36],
        cursor: None,
        bed: None,
        dimension: 0,
    }
}

fn find(events: &[DeathEvent], pred: impl Fn(&DeathEvent) -> bool) -> usize {
    events
        .iter()
        .position(pred)
        .expect("event missing from trace")
}

#[test]
fn probe_reproduces_every_frozen_native_row_byte_for_byte() {
    let output = death_probe::run_probe(INPUT.as_bytes()).unwrap();
    assert_eq!(output, NATIVE);
    assert_eq!(output.lines().count(), 581);
}

#[test]
fn lethal_armored_damage_orders_armor_health_sound_death_drops() {
    let mut case = init(1);
    case.armor = [
        Some(stack(306, 1, 0)),
        Some(stack(307, 1, 0)),
        Some(stack(308, 1, 0)),
        Some(stack(309, 1, 0)),
    ];
    let mut player = PlayerState::new(case).unwrap();
    let outcome = damage_player(&mut player, &Attacker::oracle_default(), 25).unwrap();
    assert!(outcome.accepted);
    assert_eq!(player.health, -4);
    assert!(player.dead);
    assert_eq!(player.inventory, [None; 36]);
    assert_eq!(player.armor, [None; 4]);

    let armor_begin = find(&outcome.events, |event| {
        matches!(event, DeathEvent::ArmorBegin { points: 20, .. })
    });
    let armor_end = find(&outcome.events, |event| {
        matches!(event, DeathEvent::ArmorEnd { health: -4, .. })
    });
    let hurt_particles = find(&outcome.events, |event| {
        matches!(event, DeathEvent::WorldParticles { particle_type: 2 })
    });
    let sound = find(&outcome.events, |event| {
        matches!(event, DeathEvent::WorldSound { .. })
    });
    let death_begin = find(&outcome.events, |event| {
        matches!(event, DeathEvent::DeathBegin { .. })
    });
    let first_spawn = find(&outcome.events, |event| {
        matches!(event, DeathEvent::WorldSpawn { .. })
    });
    let death_end = find(&outcome.events, |event| {
        matches!(event, DeathEvent::DeathEnd { .. })
    });
    let damage_end = find(&outcome.events, |event| {
        matches!(event, DeathEvent::DamageEnd { .. })
    });
    assert!(armor_begin < armor_end);
    assert!(armor_end < hurt_particles);
    assert!(hurt_particles < sound);
    assert!(sound < death_begin);
    assert!(death_begin < first_spawn);
    assert!(first_spawn < death_end);
    assert!(death_end < damage_end);
}

#[test]
fn equipment_drop_removes_only_cursor_and_marks_removed() {
    let mut case = init(0);
    case.inventory[0] = Some(stack(1, 1, 0));
    case.armor[0] = Some(stack(306, 1, 131));
    case.cursor = Some(stack(263, 5, 0));
    let mut player = PlayerState::new(case).unwrap();
    let events = drop_equipment(&mut player);
    assert!(player.removed);
    assert_eq!(player.cursor, None);
    assert_eq!(player.inventory[0], Some(stack(1, 1, 0)));
    assert_eq!(player.armor[0], Some(stack(306, 1, 131)));
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, DeathEvent::WorldSpawn { .. }))
            .count(),
        1
    );
}

#[test]
fn death_timers_keep_inventory_until_equipment_drop() {
    let mut case = init(0);
    case.death_time = 20;
    case.inventory[5] = Some(stack(267, 1, 10));
    case.cursor = Some(stack(263, 5, 0));
    let mut player = PlayerState::new(case).unwrap();
    let world = DeathWorld::default();
    let events = tick_player(&mut player, &world).unwrap();
    assert_eq!(player.death_time, 21);
    assert!(player.removed);
    assert_eq!(player.inventory[5], Some(stack(267, 1, 10)));
    assert_eq!(player.cursor, None);
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, DeathEvent::WorldParticle { .. }))
            .count(),
        20
    );
}

#[test]
fn invalid_bed_falls_back_to_spawn_with_message() {
    let mut case = init(0);
    case.bed = Some((4, 64, 4));
    let old = PlayerState::new(case).unwrap();
    let world = DeathWorld::new((0, 64, 0), 3, Some((4, 64, 4)), false).unwrap();
    let mut session = DeathSession::default();
    let outcome = respawn(&mut session, &old, &world, false, 0).unwrap();
    assert_eq!(outcome.player.position, (0.5, 64.0, 0.5));
    assert_eq!(outcome.player.bed, None);
    assert_eq!(outcome.player.health, 20);
    assert!(outcome.events.iter().any(|event| matches!(
        event,
        DeathEvent::PlayerMessage {
            text: "tile.bed.notValid"
        }
    )));
    assert!(outcome.events.iter().any(|event| matches!(
        event,
        DeathEvent::RespawnDone {
            health: 20,
            screen: Screen::None,
            ..
        }
    )));
}

#[test]
fn button_respawn_closes_game_over_screen() {
    let mut case = init(0);
    case.bed = Some((4, 64, 4));
    let old = PlayerState::new(case).unwrap();
    let world = DeathWorld::new((0, 64, 0), 3, Some((4, 64, 4)), true).unwrap();
    let mut session = DeathSession {
        screen: Screen::GameOver,
    };
    let outcome = click_respawn_button(&mut session, &old, &world).unwrap();
    assert_eq!(session.screen, Screen::None);
    assert_eq!(outcome.player.bed, Some((4, 64, 4)));
    assert!(matches!(
        outcome.events.first(),
        Some(DeathEvent::RespawnButtonBegin {
            screen: Screen::GameOver
        })
    ));
    assert!(matches!(
        outcome.events.last(),
        Some(DeathEvent::ScreenAfter {
            current: Screen::None
        })
    ));
}

#[test]
fn screen_transition_opens_game_over_only_when_dead() {
    let mut session = DeathSession::default();
    let dead_events = transition_screen(&mut session, 0, Screen::None);
    assert_eq!(session.screen, Screen::GameOver);
    assert!(dead_events.iter().any(|event| matches!(
        event,
        DeathEvent::ScreenAfter {
            current: Screen::GameOver
        }
    )));

    let mut session = DeathSession::default();
    let alive_events = transition_screen(&mut session, 20, Screen::None);
    assert_eq!(session.screen, Screen::None);
    assert!(
        alive_events
            .iter()
            .any(|event| matches!(event, DeathEvent::MinecraftFocus))
    );
}

#[test]
fn invalid_initial_player_is_rejected_atomically() {
    let mut case = init(20);
    case.health = 21;
    assert!(PlayerState::new(case).is_err());
}
