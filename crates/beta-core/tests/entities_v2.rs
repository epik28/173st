//! Focused ENTITIES-004 v2 tests: frozen document replay plus edge cases.
//!
//! These are model tests. Native parity is proven by the pinned
//! `native_v2.tsv` replay (and by the Codex C01 oracle), not by this file.

use std::collections::BTreeMap;

use beta_core::entities::registry::{MobKind, REGISTRY};
use beta_core::entities::v2::{
    self, Case, HurtInput, Input, V2Error, animal_panic, animal_wander, document, in_scope,
    mob_box, monster_target, skeleton_arrow, spider_climb, spider_leap, spider_melee,
};

const FIXTURE: &str = include_str!("../../../tests/fixtures/entities/native_v2.tsv");
const V1_FIXTURE: &str = include_str!("../../../tests/fixtures/entities/native.tsv");

#[test]
fn document_replays_the_frozen_v2_fixture_byte_for_byte() {
    let generated = document(&v2::corpus_cases()).expect("frozen cases are all supported");
    assert_eq!(generated, FIXTURE);

    // Pin the document shape C01 froze: 34 header lines and 184 data rows.
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for line in FIXTURE.lines().skip(34) {
        *counts.entry(line.split('\t').next().unwrap()).or_default() += 1;
    }
    assert_eq!(counts["registry"], 24);
    assert_eq!(counts["wander"], 32);
    assert_eq!(counts["panic"], 32);
    assert_eq!(counts["target"], 32);
    assert_eq!(counts["melee"], 16);
    assert_eq!(counts["leap"], 16);
    assert_eq!(counts["climb"], 16);
    assert_eq!(counts["arrow"], 16);
    assert_eq!(counts.values().sum::<usize>(), 184);
}

#[test]
fn v2_registry_scope_is_additive_to_v1() {
    // The v1 document stays frozen at four in-scope rows.
    let v1_scoped: Vec<_> = REGISTRY
        .iter()
        .filter(|entry| entry.in_scope)
        .map(|entry| entry.name)
        .collect();
    assert_eq!(v1_scoped, ["Creeper", "Pig", "Sheep", "Zombie"]);
    assert!(V1_FIXTURE.starts_with("#ENTITIES_NATIVE 1 "));

    // v2 marks exactly eight rows in scope, in the pinned lexicographic order.
    assert_eq!(
        v2::IN_SCOPE,
        [
            "Chicken", "Cow", "Creeper", "Pig", "Sheep", "Skeleton", "Spider", "Zombie"
        ]
    );
    for entry in REGISTRY {
        assert_eq!(in_scope(entry.name), v2::IN_SCOPE.contains(&entry.name));
        assert_eq!(
            in_scope(entry.name),
            matches!(
                entry.name,
                "Chicken" | "Cow" | "Creeper" | "Pig" | "Sheep" | "Skeleton" | "Spider" | "Zombie"
            )
        );
    }

    // Native constructor facts for the four new types.
    for (kind, width, height, health) in [
        (MobKind::Chicken, 0.3f32, 0.4f32, 4),
        (MobKind::Cow, 0.9, 1.3, 10),
        (MobKind::Skeleton, 0.6, 1.8, 20),
        (MobKind::Spider, 1.4, 0.9, 20),
    ] {
        let profile = kind.v2_profile().expect("v2 profile");
        assert_eq!(
            (profile.width, profile.height, profile.health),
            (width, height, health)
        );
    }
    assert_eq!(MobKind::Zombie.v2_profile(), None);
    assert_eq!(MobKind::V2_CORPUS.len(), 4);
}

#[test]
fn wander_keeps_the_native_rng_order_and_first_candidate() {
    for (seed, expected) in [
        (0i64, (9, 3, 10)),
        (1, (10, 0, 4)),
        (42, (5, 1, 11)),
        (12_345, (12, 0, 13)),
    ] {
        let chicken = animal_wander(MobKind::Chicken, seed);
        assert_eq!((chicken.tx, chicken.ty, chicken.tz), expected);
        assert_eq!(chicken.path_len, 1);
        assert_eq!(
            chicken.events,
            vec![format!(
                "path_coords:{};{};{}",
                expected.0, expected.1, expected.2
            )]
        );
        // Same stream and position, so the Cow follows the Chicken exactly.
        assert_eq!(animal_wander(MobKind::Cow, seed), chicken);
    }
}

#[test]
fn panic_keeps_raw_knockback_bits_and_the_cooldown_boundary() {
    let chicken = animal_panic(MobKind::Chicken, 0).expect("fresh hurt reaction");
    assert!(chicken.applied);
    assert_eq!(
        (
            chicken.health_before,
            chicken.health_after,
            chicken.by,
            chicken.au
        ),
        (4, 2, 20, 2)
    );
    assert_eq!((chicken.aa, chicken.ab), (10, 10));
    assert_eq!(chicken.a_p.to_bits(), 0xbfd2_1a18_5bb8_7f5f);
    assert_eq!(chicken.a_q.to_bits(), 0x3fd9_9999_a000_0000);
    assert_eq!(chicken.a_r.to_bits(), 0xbfd2_1a18_5bb8_7f5f);
    assert_eq!(chicken.ac.to_bits(), 0x4234_0000);
    assert_eq!(chicken.events, vec!["effect:2", "sound:mob.chickenhurt"]);

    let cow = animal_panic(MobKind::Cow, 0).expect("fresh hurt reaction");
    assert_eq!((cow.health_before, cow.health_after), (10, 8));
    assert_eq!(cow.a_p.to_bits(), chicken.a_p.to_bits());
    assert_eq!(cow.events, vec!["effect:2", "sound:mob.cowhurt"]);

    let blocked = animal_panic(MobKind::Chicken, 1).expect("cooldown rejection");
    assert!(!blocked.applied);
    assert_eq!((blocked.health_after, blocked.by, blocked.au), (4, 300, 5));
    assert_eq!([blocked.a_p, blocked.a_q, blocked.a_r], [0.0; 3]);
    assert_eq!(blocked.ac.to_bits(), 0);
    assert!(blocked.events.is_empty());

    let base = HurtInput {
        health: 20,
        max_health: 20,
        by_before: 0,
        recent_damage: 0,
        amount: 2,
        attacker: [9.5, 2.0, 9.5],
        victim: [8.5, 2.0, 8.5],
        yaw: 0.0,
    };
    // by == E/2 is not the cooldown branch.
    let boundary = v2::hurt_reaction(
        MobKind::Cow,
        HurtInput {
            by_before: 10,
            ..base
        },
    )
    .unwrap();
    assert!(boundary.applied);
    // by > E/2 with amount <= au chips nothing and applies no knockback.
    let chipped = v2::hurt_reaction(
        MobKind::Cow,
        HurtInput {
            by_before: 11,
            recent_damage: 5,
            amount: 7,
            ..base
        },
    )
    .unwrap();
    assert!(!chipped.applied);
    assert_eq!((chipped.health_after, chipped.au), (18, 7));
    assert!(chipped.events.is_empty());
    // A dead victim never takes damage.
    let dead = v2::hurt_reaction(MobKind::Cow, HurtInput { health: 0, ..base }).unwrap();
    assert!(!dead.applied);
    // The native Math.random retry is rejected instead of invented.
    assert_eq!(
        v2::hurt_reaction(
            MobKind::Cow,
            HurtInput {
                attacker: [8.5, 2.0, 8.5],
                ..base
            },
        ),
        Err(V2Error::CoincidentAttacker)
    );
}

#[test]
fn target_respects_the_spider_brightness_gate_and_visibility() {
    let player = Some([10.9, 2.0, 8.5]);
    let spider = monster_target(MobKind::Spider, 0.0, player, false);
    assert!(spider.found);
    assert_eq!((spider.tx, spider.ty, spider.tz), (10, 2, 8));
    assert_eq!(spider.brightness.to_bits(), 0);
    assert!(!monster_target(MobKind::Spider, 0.5, player, true).found);
    assert!(monster_target(MobKind::Spider, 0.49, player, true).found);

    // Skeletons use gz.g_(): brightness is irrelevant, visibility is not.
    assert!(monster_target(MobKind::Skeleton, 1.0, player, true).found);
    assert!(!monster_target(MobKind::Skeleton, 0.0, player, false).found);
    assert!(!monster_target(MobKind::Skeleton, 0.0, None, true).found);
    // Passive mobs return null.
    assert!(!monster_target(MobKind::Cow, 0.0, player, true).found);
}

#[test]
fn melee_gates_on_cooldown_distance_and_vertical_overlap() {
    let spider_box = mob_box(MobKind::Spider, [8.5, 2.0, 8.5]).unwrap();
    let player_box = beta_core::geometry::Aabb::new([8.6, 2.0, 8.2], [9.2, 3.8, 8.8]);

    let hit = spider_melee(1.5, 0, 2, 100, player_box, spider_box);
    assert_eq!((hit.ae_after, hit.target_health_after), (20, 98));
    assert_eq!(hit.events, vec!["effect:2", "sound:random.hurt"]);

    // Strict distance bound and cooldown gate.
    assert_eq!(
        spider_melee(2.0, 0, 2, 100, player_box, spider_box).ae_after,
        0
    );
    assert_eq!(
        spider_melee(1.5, 1, 2, 100, player_box, spider_box).ae_after,
        1
    );
    // No vertical overlap -> no hit even at close distance.
    let high = beta_core::geometry::Aabb::new([8.6, 5.0, 8.2], [9.2, 6.8, 8.8]);
    let miss = spider_melee(1.5, 0, 2, 100, high, spider_box);
    assert!(!miss.events.contains(&"effect:2"));
    assert_eq!(miss.target_health_after, 100);
    // The damage value is an input, not a hard-coded mob constant.
    assert_eq!(
        spider_melee(1.5, 0, 5, 100, player_box, spider_box).target_health_after,
        95
    );
}

#[test]
fn leap_draws_one_bound_and_only_moves_when_grounded() {
    let target = [12.5, 2.0, 8.5];
    let position = [8.5, 2.0, 8.5];
    for (seed, jumps) in [(0i64, true), (1, false), (42, true), (12_345, false)] {
        let leap = spider_leap(seed, true, 4.0, 0.0, target, position, 0, [0.0; 3]);
        assert_eq!(
            leap.a_p.to_bits(),
            if jumps { 0x3fd9_9999_a000_0000 } else { 0 }
        );
        assert_eq!(
            leap.a_q.to_bits(),
            if jumps { 0x3fd9_9999_a000_0000 } else { 0 }
        );
        assert_eq!(leap.a_r.to_bits(), 0);
        assert_eq!((leap.ae_after, leap.target_found), (0, false));
        // Airborne spiders keep the RNG draw but never leap.
        let airborne = spider_leap(seed, false, 4.0, 0.0, target, position, 0, [0.0; 3]);
        assert_eq!([airborne.a_p, airborne.a_q, airborne.a_r], [0.0; 3]);
    }
    // Outside (2, 6) the native code draws nothing and cannot leap.
    let far = spider_leap(0, true, 6.0, 0.0, target, position, 0, [0.0; 3]);
    assert_eq!([far.a_p, far.a_q, far.a_r], [0.0; 3]);
}

#[test]
fn climb_reproduces_the_native_wall_and_free_bits() {
    let against_wall = spider_climb(true, 3);
    assert!(against_wall.collided_horizontally);
    assert!(against_wall.on_ladder);
    assert_eq!(against_wall.a_q, 0x3fbe_1b08_a3d7_0a3e);
    assert_eq!(against_wall.a_p, 0);

    let free = spider_climb(false, 3);
    assert!(!free.collided_horizontally);
    assert!(!free.on_ladder);
    assert_eq!(free.a_q, 0xbfcd_81eb_bb28_34ac);
    assert_eq!(free.a_p, 0x3fb4_7953_07e0_cb3d);

    let none = spider_climb(true, 0);
    assert_eq!((none.a_p, none.a_q), (0, 0));
    assert!(!none.collided_horizontally);
}

#[test]
fn skeleton_arrow_keeps_yaw_pitch_and_arrow_height_bits() {
    let shot = skeleton_arrow(0, 0, 4.0, 12.0, 4.0, 0.0);
    assert!(shot.fired);
    assert_eq!(shot.ae_after, 30);
    assert_eq!(shot.yaw.to_bits(), 0xc2b4_0000);
    assert_eq!(shot.sound_pitch.to_bits(), 0x3f5c_a271);
    assert_eq!(shot.arrow_y.map(f64::to_bits), Some(0x4013_51eb_8180_0000));
    assert_eq!(shot.events, vec!["sound:random.bow", "spawn"]);
    assert_eq!((shot.far_fired, shot.far_ae_after), (false, 0));

    let cooling = skeleton_arrow(0, 30, 4.0, 12.0, 4.0, 0.0);
    assert!(!cooling.fired);
    assert_eq!(cooling.ae_after, 30);
    assert_eq!(cooling.yaw.to_bits(), 0xc2b4_0000);
    assert_eq!(cooling.sound_pitch.to_bits(), 0);
    assert_eq!(cooling.arrow_y, None);

    let out_of_range = skeleton_arrow(0, 0, 10.0, 12.0, 4.0, 0.0);
    assert!(!out_of_range.fired);
    assert_eq!(out_of_range.yaw.to_bits(), 0);

    let far = skeleton_arrow(0, 0, 4.0, 4.0, 4.0, 0.0);
    assert!(far.far_fired);
    assert_eq!(far.far_ae_after, 30);
}

#[test]
fn document_rejects_cases_outside_the_frozen_matrix() {
    let base = Case {
        mob: MobKind::Cow,
        seed: 0,
        tick: 0,
        input: Input::Air,
    };
    assert_eq!(
        document(&[Case {
            mob: MobKind::Creeper,
            ..base
        }]),
        Err(V2Error::UnsupportedMob(MobKind::Creeper))
    );
    assert_eq!(
        document(&[Case { tick: 2, ..base }]),
        Err(V2Error::InvalidTick(2))
    );
    // A partial case list is accepted (probe-level order is enforced by the
    // probe parser), and the registry block is always complete.
    let single = document(&[base]).unwrap();
    assert_eq!(
        single
            .lines()
            .filter(|line| line.starts_with("registry\t"))
            .count(),
        24
    );
    assert_eq!(
        single
            .lines()
            .filter(|line| line.starts_with("wander\t"))
            .count(),
        1
    );
    assert_eq!(
        single
            .lines()
            .filter(|line| line.starts_with("panic\t"))
            .count(),
        1
    );
}
