//! Focused, native-evidenced durability tests.
//!
//! These cover the matrix edges, repeated breaking and the non-damageable
//! no-op, and replay the frozen 2591-row native fixture through the probe
//! adapter. They are not acceptance proof on their own; byte-exact parity is
//! checked by `tools/parity/run.py durability`.

#[allow(dead_code)]
#[path = "../examples/durability_probe.rs"]
mod durability_probe;

use beta_core::items::{DamageHolder, ItemKind, ItemStack};

const INPUT: &str = include_str!("../../../tests/fixtures/durability/input.tsv");
const NATIVE: &str = include_str!("../../../tests/fixtures/durability/native.tsv");

fn stack(id: u16, count: u8, damage: u16) -> ItemStack {
    ItemStack::from_native_fields(id, count, damage).unwrap()
}

fn repeat_start() -> u8 {
    INPUT
        .lines()
        .find_map(|line| line.strip_prefix("repeat_until_break\t"))
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn probe_reproduces_every_frozen_native_row_byte_for_byte() {
    let output = durability_probe::run_probe(INPUT.as_bytes()).unwrap();
    assert_eq!(output, NATIVE);
    assert_eq!(output.lines().count(), 2592);
}

#[test]
fn damage_accumulates_without_clamping_and_breaks_only_above_max() {
    let mut item = stack(267, 2, 249);
    assert_eq!(item.max_damage(), 250);

    // amount 1: damage 249 -> 250, still intact.
    let outcome = item.apply_damage(1, DamageHolder::None);
    assert_eq!((item.count(), item.signed_damage()), (2, 250));
    assert!(!outcome.broke_item);
    assert!(item.damaged());

    // amount 1: 251 > 250 breaks exactly one item, resets damage, player stat.
    let outcome = item.apply_damage(1, DamageHolder::Player);
    assert_eq!((item.count(), item.signed_damage()), (1, 0));
    assert!(outcome.broke_item);
    assert_eq!(outcome.stat_item, Some(267));
    assert!(!item.damaged());

    // amount 1 after the break starts from zero.
    let outcome = item.apply_damage(1, DamageHolder::Player);
    assert_eq!((item.count(), item.signed_damage()), (1, 1));
    assert!(!outcome.broke_item);
    assert_eq!(outcome.stat_item, None);

    // amount 0 is a no-op.
    let outcome = item.apply_damage(0, DamageHolder::Player);
    assert_eq!((item.count(), item.signed_damage()), (1, 1));
    assert_eq!(outcome, Default::default());

    // amount max from zero reaches exactly max without breaking.
    let mut item = stack(267, 1, 0);
    let outcome = item.apply_damage(250, DamageHolder::Player);
    assert_eq!((item.count(), item.signed_damage()), (1, 250));
    assert!(!outcome.broke_item);

    // amount max+1 breaks from max and consumes the last item.
    let outcome = item.apply_damage(251, DamageHolder::Player);
    assert_eq!((item.count(), item.signed_damage()), (0, 0));
    assert!(outcome.broke_item);
    assert_eq!(outcome.stat_item, Some(267));

    // A non-player holder never emits the stat event.
    let mut item = stack(267, 1, 250);
    let outcome = item.apply_damage(1, DamageHolder::None);
    assert!(outcome.broke_item);
    assert_eq!(outcome.stat_item, None);
}

#[test]
fn negative_amounts_are_not_clamped() {
    let mut item = stack(256, 1, 0);
    let outcome = item.apply_damage(-1, DamageHolder::Player);
    assert_eq!(item.signed_damage(), -1);
    assert_eq!(item.damage(), 0);
    assert!(!item.damaged());
    assert!(!outcome.broke_item);

    // The signed value is preserved for the next native addition.
    item.apply_damage(1, DamageHolder::Player);
    assert_eq!(item.signed_damage(), 0);
}

#[test]
fn non_damageable_stack_is_a_full_no_op() {
    let mut item = stack(1, 10, 0);
    assert!(!item.damageable());
    let outcome = item.apply_damage(i32::MAX, DamageHolder::Player);
    assert_eq!((item.count(), item.signed_damage()), (10, 0));
    assert_eq!(outcome, Default::default());
}

#[test]
fn repeat_until_break_breaks_once_per_count_and_finishes_empty() {
    let start = repeat_start();
    for id in [256, 267, 276, 359] {
        let max = u32::from(ItemKind::from_native_id(id).unwrap().max_damage());
        let mut item = stack(id, start, 0);
        let mut stats = Vec::new();
        for step in 1..=start as u32 * (max + 1) {
            let before = u32::from(item.count());
            let outcome = item.apply_damage(1, DamageHolder::Player);
            if outcome.broke_item {
                stats.push((step, before));
                assert_eq!(item.signed_damage(), 0);
            } else {
                assert_eq!(item.signed_damage(), step as i32 % (max as i32 + 1));
            }
            assert_eq!(outcome.stat_item, outcome.broke_item.then_some(id));
        }
        assert_eq!(item.count(), 0);
        assert_eq!(item.signed_damage(), 0);
        assert!(stats.iter().all(|(step, _)| step % (max + 1) == 0));
        assert_eq!(stats.len(), usize::from(start));
    }
}

#[test]
fn repeat_from_count_two_breaks_twice() {
    let max = u32::from(ItemKind::from_native_id(267).unwrap().max_damage());
    let mut item = stack(267, 2, 0);
    let mut breaks = Vec::new();
    for step in 1..=2 * (max + 1) {
        if item.apply_damage(1, DamageHolder::Player).broke_item {
            breaks.push((step, item.count()));
        }
    }
    assert_eq!(breaks, [(max + 1, 1), (2 * (max + 1), 0)]);
    assert_eq!(item.signed_damage(), 0);
}
