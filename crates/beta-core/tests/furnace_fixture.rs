//! Focused, native-evidenced tests for the pure furnace state machine.
//!
//! The corpus replay checks all 17 frozen cases / 3938 tick rows against
//! `tests/fixtures/furnace/native.tsv`, and the registry test checks the
//! compiled-in smelting/fuel tables against `registry.tsv`. These are unit
//! level checks; byte-exact acceptance is `tools/parity/run.py furnace --strict`
//! through `crates/beta-core/examples/furnace_probe.rs`.

use std::collections::BTreeMap;

use beta_core::furnace::{
    FURNACE_SLOT_COUNT, FurnaceEvent, FurnaceStack, FurnaceState, FurnaceWorld, MAX_COOK_TIME,
    MAX_STACK_DAMAGE, MAX_TIMER, can_smelt, fuel_ticks, smelting_result, tick,
};
use beta_core::items::ItemStack;

const INPUT_TSV: &str = include_str!("../../../tests/fixtures/furnace/input.tsv");
const NATIVE_TSV: &str = include_str!("../../../tests/fixtures/furnace/native.tsv");
const REGISTRY_TSV: &str = include_str!("../../../tests/fixtures/furnace/registry.tsv");

fn parse_stack(token: &str) -> Option<FurnaceStack> {
    if token == "-" {
        return None;
    }
    let fields: Vec<&str> = token.split(',').collect();
    assert_eq!(fields.len(), 3, "bad stack {token}");
    Some(
        FurnaceStack::new(
            fields[0].parse().unwrap(),
            fields[1].parse().unwrap(),
            fields[2].parse().unwrap(),
        )
        .unwrap(),
    )
}

fn format_stack(stack: Option<FurnaceStack>) -> String {
    match stack {
        None => "-".to_owned(),
        Some(stack) => format!("{},{},{}", stack.id(), stack.count(), stack.damage()),
    }
}

fn format_events(events: &[FurnaceEvent]) -> String {
    if events.is_empty() {
        return "-".to_owned();
    }
    events
        .iter()
        .map(|event| match event {
            FurnaceEvent::Lit(true) => "set_block=62;set_meta=2;set_te".to_owned(),
            FurnaceEvent::Lit(false) => "set_block=61;set_meta=2;set_te".to_owned(),
            FurnaceEvent::MarkDirty => "mark_dirty".to_owned(),
        })
        .collect::<Vec<_>>()
        .join(";")
}

#[test]
fn frozen_native_corpus_matches_every_tick() {
    let mut native_rows: BTreeMap<&str, Vec<Vec<&str>>> = BTreeMap::new();
    let mut native_lines = NATIVE_TSV.lines();
    let native_header: Vec<&str> = native_lines.next().unwrap().split('\t').collect();
    assert_eq!(native_header.len(), 17);
    for line in native_lines {
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(fields.len(), 17, "bad native row {line}");
        native_rows.entry(fields[0]).or_default().push(fields);
    }

    let mut input_lines = INPUT_TSV.lines();
    let input_header: Vec<&str> = input_lines.next().unwrap().split('\t').collect();
    assert_eq!(input_header.len(), 9);
    let mut total_ticks = 0;
    for line in input_lines {
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(fields.len(), 9, "bad input row {line}");
        let case = fields[0];
        let mut slots = [None; FURNACE_SLOT_COUNT];
        for (slot, token) in slots.iter_mut().zip(&fields[4..7]) {
            *slot = parse_stack(token);
        }
        let mut state = FurnaceState::new(
            slots,
            fields[1].parse().unwrap(),
            fields[3].parse().unwrap(),
            fields[2].parse().unwrap(),
        )
        .unwrap();
        let world = FurnaceWorld {
            remote: fields[7] == "1",
        };
        let ticks: usize = fields[8].parse().unwrap();
        let expected = native_rows
            .get(case)
            .unwrap_or_else(|| panic!("missing native case {case}"));
        assert_eq!(expected.len(), ticks, "tick count for {case}");
        for (index, row) in expected.iter().enumerate() {
            let before = state.clone();
            let result = tick(&mut state, world);
            let actual = [
                case.to_owned(),
                (index + 1).to_string(),
                before.burn_time().to_string(),
                state.burn_time().to_string(),
                before.cook_time().to_string(),
                state.cook_time().to_string(),
                before.current_item_burn_time().to_string(),
                state.current_item_burn_time().to_string(),
                format_stack(before.slot(0)),
                format_stack(state.slot(0)),
                format_stack(before.slot(1)),
                format_stack(state.slot(1)),
                format_stack(before.slot(2)),
                format_stack(state.slot(2)),
                u8::from(can_smelt(&before)).to_string(),
                u8::from(can_smelt(&state)).to_string(),
                format_events(&result.events),
            ];
            assert_eq!(
                actual.as_slice(),
                row.as_slice(),
                "case {case} tick {}",
                index + 1
            );
            total_ticks += 1;
        }
    }
    assert_eq!(total_ticks, 3938);
}

#[test]
fn registry_table_matches_the_frozen_native_capture() {
    let mut recipes = 0;
    let mut fuels = 0;
    for line in REGISTRY_TSV.lines().skip(1) {
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(fields.len(), 6, "bad registry row {line}");
        let key: u16 = fields[1].parse().unwrap();
        match fields[0] {
            "recipe" => {
                let result = smelting_result(key).unwrap_or_else(|| panic!("missing recipe {key}"));
                assert_eq!(result.id().to_string(), fields[2]);
                assert_eq!(result.count().to_string(), fields[3]);
                assert_eq!(result.damage().to_string(), fields[4]);
                assert_eq!(fields[5], "-");
                recipes += 1;
            }
            "fuel" => {
                let stack = FurnaceStack::new(key, 1, 0).unwrap();
                assert_eq!(fuel_ticks(Some(stack)).to_string(), fields[5]);
                assert_eq!((fields[2], fields[3], fields[4]), ("-", "-", "-"));
                fuels += 1;
            }
            other => panic!("unexpected registry kind {other}"),
        }
    }
    assert_eq!((recipes, fuels), (10, 19));
    assert_eq!(fuel_ticks(None), 0);
    assert_eq!(smelting_result(999), None);
}

#[test]
fn invalid_stacks_and_timers_are_rejected() {
    assert!(FurnaceStack::new(999, 1, 0).is_err());
    assert!(FurnaceStack::new(1, 0, 0).is_err());
    assert!(FurnaceStack::new(267, 2, 0).is_err());
    assert!(FurnaceStack::new(1, 1, MAX_STACK_DAMAGE + 1).is_err());
    assert!(FurnaceStack::new(1, 1, MAX_STACK_DAMAGE).is_ok());

    assert!(FurnaceState::new([None; FURNACE_SLOT_COUNT], -1, 0, 0).is_err());
    assert!(FurnaceState::new([None; FURNACE_SLOT_COUNT], 0, -1, 0).is_err());
    assert!(FurnaceState::new([None; FURNACE_SLOT_COUNT], 0, 0, -1).is_err());
    assert!(FurnaceState::new([None; FURNACE_SLOT_COUNT], MAX_TIMER + 1, 0, 0).is_err());
    assert!(FurnaceState::new([None; FURNACE_SLOT_COUNT], 0, MAX_TIMER + 1, 0).is_err());
    assert!(FurnaceState::new([None; FURNACE_SLOT_COUNT], 0, 0, MAX_COOK_TIME + 1).is_err());
    assert!(
        FurnaceState::new(
            [None; FURNACE_SLOT_COUNT],
            MAX_TIMER,
            MAX_TIMER,
            MAX_COOK_TIME
        )
        .is_ok()
    );
}

#[test]
fn item_stack_conversion_is_lossless_only_when_representable() {
    let item = ItemStack::new(265, 1, 0).unwrap();
    let furnace = FurnaceStack::from(item);
    assert_eq!(furnace.to_item_stack(), Some(item));

    let native_only = FurnaceStack::new(265, 1, 1).unwrap();
    assert_eq!(native_only.to_item_stack(), None);
    assert!(native_only.same_item_and_damage(FurnaceStack::new(265, 1, 1).unwrap()));
    assert!(!native_only.same_item_and_damage(FurnaceStack::new(265, 1, 0).unwrap()));
    assert!(!native_only.same_item_and_damage(FurnaceStack::new(266, 1, 1).unwrap()));
}

#[test]
fn remote_world_skips_local_work_and_events() {
    let input = FurnaceStack::new(15, 1, 0).unwrap();
    let fuel = FurnaceStack::new(263, 1, 0).unwrap();
    let mut state = FurnaceState::new([Some(input), Some(fuel), None], 10, 1600, 199).unwrap();
    let result = tick(&mut state, FurnaceWorld { remote: true });
    assert_eq!(state.burn_time(), 9);
    assert_eq!(state.cook_time(), 199);
    assert_eq!(state.current_item_burn_time(), 1600);
    assert_eq!(state.slot(1), Some(fuel));
    assert!(result.events.is_empty());
}

#[test]
fn empty_fuel_extinguishes_and_resets_cook() {
    let input = FurnaceStack::new(15, 1, 0).unwrap();
    let mut state = FurnaceState::new([Some(input), None, None], 1, 1600, 100).unwrap();
    let result = tick(&mut state, FurnaceWorld::default());
    assert_eq!(state.burn_time(), 0);
    assert_eq!(state.cook_time(), 0);
    assert_eq!(state.current_item_burn_time(), 0);
    assert_eq!(
        result.events,
        vec![FurnaceEvent::Lit(false), FurnaceEvent::MarkDirty]
    );
}

#[test]
fn refuel_while_burning_keeps_lit_state() {
    let input = FurnaceStack::new(15, 1, 0).unwrap();
    let fuel = FurnaceStack::new(263, 1, 0).unwrap();
    let mut state = FurnaceState::new([Some(input), Some(fuel), None], 1, 100, 0).unwrap();
    let result = tick(&mut state, FurnaceWorld::default());
    assert_eq!(state.burn_time(), 1600);
    assert_eq!(state.current_item_burn_time(), 1600);
    assert_eq!(state.cook_time(), 1);
    assert_eq!(state.slot(1), None);
    assert_eq!(result.events, vec![FurnaceEvent::MarkDirty]);
}

#[test]
fn cook_completion_produces_the_registry_result() {
    let input = FurnaceStack::new(15, 1, 0).unwrap();
    let mut state = FurnaceState::new([Some(input), None, None], 100, 1600, 199).unwrap();
    let result = tick(&mut state, FurnaceWorld::default());
    assert_eq!(state.cook_time(), 0);
    assert_eq!(state.slot(0), None);
    let output = state.slot(2).unwrap();
    assert_eq!((output.id(), output.count(), output.damage()), (265, 1, 0));
    assert_eq!(result.events, vec![FurnaceEvent::MarkDirty]);
}

#[test]
fn full_or_mismatched_output_blocks_smelting() {
    let input = FurnaceStack::new(15, 1, 0).unwrap();
    let full = FurnaceStack::new(265, 64, 0).unwrap();
    let state = FurnaceState::new([Some(input), None, Some(full)], 100, 1600, 199).unwrap();
    assert!(!can_smelt(&state));

    let mismatched = FurnaceStack::new(265, 1, 1).unwrap();
    let state = FurnaceState::new([Some(input), None, Some(mismatched)], 100, 1600, 199).unwrap();
    assert!(!can_smelt(&state));

    let stackable = FurnaceStack::new(265, 1, 0).unwrap();
    let state = FurnaceState::new([Some(input), None, Some(stackable)], 100, 1600, 199).unwrap();
    assert!(can_smelt(&state));
}

#[test]
fn fuel_is_not_consumed_without_a_smeltable_input() {
    let fuel = FurnaceStack::new(263, 1, 0).unwrap();
    let mut state = FurnaceState::new([None, Some(fuel), None], 0, 0, 0).unwrap();
    for _ in 0..10 {
        let result = tick(&mut state, FurnaceWorld::default());
        assert!(result.events.is_empty());
    }
    assert_eq!(state.slot(1), Some(fuel));
    assert_eq!(state.burn_time(), 0);
    assert_eq!(state.current_item_burn_time(), 0);
}
