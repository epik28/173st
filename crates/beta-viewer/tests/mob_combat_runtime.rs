//! ENTITIES-003 A02 viewer-runtime tests: stable per-kind combat entries,
//! left-click routing, atomic death/drop publication and collection of mob
//! melee damage for the accepted survival path. These are component tests,
//! not a native-parity claim; the native decisions are ENTITIES-001's frozen
//! corpus and the composition has no new native oracle.

#[path = "../src/mob_combat_runtime.rs"]
#[allow(dead_code)]
mod mob_combat_runtime;

use beta_core::entities::registry::MobKind;
use beta_core::entities_combat::{AttackRay, CombatError};
use beta_core::geometry::Aabb;
use mob_combat_runtime::{MobCombatRuntime, MobPose, VIEWER_MOB_MAX_HEALTH};

fn pose(kind: MobKind, position: [f64; 3]) -> MobPose {
    MobPose {
        kind,
        position,
        bbox: Aabb::new(
            [position[0] - 0.3, position[1], position[2] - 0.3],
            [position[0] + 0.3, position[1] + 1.8, position[2] + 0.3],
        ),
    }
}

fn ray(origin: [f64; 3], direction: [f64; 3]) -> AttackRay {
    AttackRay::new(origin, direction).unwrap()
}

#[test]
fn attack_routes_through_cooldown_and_rejects_atomically() {
    let mut runtime = MobCombatRuntime::new(1);
    runtime
        .register(pose(MobKind::Zombie, [0.0; 3]), VIEWER_MOB_MAX_HEALTH)
        .unwrap();
    let ray = ray([-2.0, 0.9, 0.0], [1.0, 0.0, 0.0]);
    let first = runtime.attack(ray, 3.0, None, false).unwrap();
    assert_eq!(first.target, Some(0));
    assert!(first.hit);
    assert_eq!(runtime.health(MobKind::Zombie), Some(19));
    assert!(!runtime.is_dead(MobKind::Zombie));
    assert!(runtime.take_drops().is_empty());

    let blocked = runtime.attack(ray, 3.0, None, false).unwrap();
    assert!(!blocked.hit);
    assert_eq!(runtime.health(MobKind::Zombie), Some(19));

    // Invalid inputs are rejected without touching health or drops.
    assert_eq!(
        runtime.attack(ray, 3.0, Some(360), false),
        Err(CombatError::InvalidHeldItem(360))
    );
    assert_eq!(
        runtime.attack(ray, f32::NAN, None, false),
        Err(CombatError::InvalidReach)
    );
    assert_eq!(runtime.health(MobKind::Zombie), Some(19));
    assert!(runtime.take_drops().is_empty());
}

#[test]
fn killing_blow_publishes_death_and_drops_together() {
    let mut runtime = MobCombatRuntime::new(42);
    let sheep = pose(MobKind::Sheep, [4.0, 2.0, -4.0]);
    runtime.register(sheep, VIEWER_MOB_MAX_HEALTH).unwrap();
    let ray = ray([4.0, 2.9, -6.0], [0.0, 0.0, 1.0]);

    // Diamond sword: 10 damage, then the native half-health gate opens at 10.
    let first = runtime.attack(ray, 3.0, Some(276), false).unwrap();
    assert!(first.hit);
    assert!(!first.died);
    assert!(runtime.take_drops().is_empty());
    assert!(!runtime.is_dead(MobKind::Sheep));

    for _ in 0..10 {
        runtime.tick(&[sheep], [0.0; 3], 20).unwrap();
    }
    let lethal = runtime.attack(ray, 3.0, Some(276), false).unwrap();
    assert!(lethal.died);
    assert_eq!(lethal.health_after, 0);
    assert_eq!(lethal.drop_ids, vec![35]);
    assert!(runtime.is_dead(MobKind::Sheep));

    let drops = runtime.take_drops();
    assert_eq!(drops.len(), 1);
    assert_eq!(drops[0].stack.id(), 35);
    assert_eq!(drops[0].entity.motion.position, [4.0, 2.0, -4.0]);
    assert_eq!(drops[0].entity.tick.pickup_delay, 10);
    assert!(runtime.take_drops().is_empty());

    // A dead mob is no longer a target.
    let after = runtime.attack(ray, 3.0, Some(276), false).unwrap();
    assert_eq!(after.target, None);
}

#[test]
fn mob_melee_obeys_radius_and_twenty_tick_cooldown() {
    let mut runtime = MobCombatRuntime::new(7);
    let zombie = pose(MobKind::Zombie, [0.0; 3]);
    runtime.register(zombie, VIEWER_MOB_MAX_HEALTH).unwrap();

    let hit = runtime.tick(&[zombie], [1.5, 0.0, 0.0], 20).unwrap();
    assert_eq!(hit.damage, 5);
    assert_eq!(hit.attackers, 1);
    assert!(hit.events.iter().any(|event| event == "sound:random.hurt"));

    let blocked = runtime.tick(&[zombie], [1.5, 0.0, 0.0], 20).unwrap();
    assert_eq!(blocked.damage, 0);

    // The cooldown reaches zero 19 ticks later; exactly one more hit lands
    // within the next 20 ticks.
    let mut damages = Vec::new();
    for _ in 0..20 {
        damages.push(runtime.tick(&[zombie], [1.5, 0.0, 0.0], 20).unwrap().damage);
    }
    assert_eq!(damages.iter().sum::<i32>(), 5);
    assert_eq!(damages.iter().filter(|damage| **damage == 5).count(), 1);

    // Outside the native 16-block follow range nothing is even targeted.
    let mut rng_free = MobCombatRuntime::new(7);
    rng_free.register(zombie, VIEWER_MOB_MAX_HEALTH).unwrap();
    let far = rng_free.tick(&[zombie], [17.0, 0.0, 0.0], 20).unwrap();
    assert_eq!(far.damage, 0);
    assert!(
        far.events
            .iter()
            .all(|event| !event.starts_with("path_entity"))
    );

    // A dead player takes no further damage.
    let dead_player = rng_free.tick(&[zombie], [1.0, 0.0, 0.0], 0).unwrap();
    assert_eq!(dead_player.damage, 0);
}

#[test]
fn missing_mob_is_retired_without_drops() {
    let mut runtime = MobCombatRuntime::new(0);
    runtime
        .register(pose(MobKind::Pig, [1.0, 2.0, 3.0]), VIEWER_MOB_MAX_HEALTH)
        .unwrap();
    runtime.sync(&[]).unwrap();
    assert!(runtime.is_dead(MobKind::Pig));
    assert!(runtime.take_drops().is_empty());
    // The accepted runtime is the one that already removed the mob; no
    // combat drop may be invented for a disappearing entity.
    runtime.sync(&[]).unwrap();
}
