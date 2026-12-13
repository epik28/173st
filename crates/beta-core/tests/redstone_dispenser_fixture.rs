//! Focused dispenser checks against the frozen REDSTONE-001-C01
//! extended corpus (`x-dispenser-*` cases).
//!
//! The case-segment tests compare the probe output with
//! `tests/fixtures/redstone_extended/native.tsv` byte-for-byte for
//! each dispenser case; the remaining tests pin the native branch
//! outcomes (delay-4 schedule, exactly one slot-selection draw for
//! arrows, spawn/blockfx records, the no-RNG empty path and the
//! item decrement).

#[allow(dead_code)]
#[path = "../examples/redstone_probe.rs"]
mod redstone_probe;

const INPUT: &str = include_str!("../../../tests/fixtures/redstone_extended/input.tsv");
const NATIVE: &str = include_str!("../../../tests/fixtures/redstone_extended/native.tsv");

fn run_ok(input: &str) -> String {
    redstone_probe::run(input.as_bytes()).expect("frozen redstone extended input runs")
}

/// The full `case` ... `#case_end` segment for one case, with its
/// trailing LF, exactly as it appears in the file.
fn case_segment(text: &str, name: &str) -> String {
    let mut inside = false;
    let mut out: Vec<&str> = Vec::new();
    for line in text.lines() {
        if line.starts_with("case\t") {
            inside = line.split('\t').nth(1) == Some(name);
            if inside {
                out.push(line);
            }
            continue;
        }
        if inside {
            out.push(line);
            if line.starts_with("#case_end\t") {
                inside = false;
            }
        }
    }
    assert!(!out.is_empty(), "case {name} not found");
    format!("{}\n", out.join("\n"))
}

fn case_block<'a>(output: &'a str, name: &str) -> Vec<&'a str> {
    let mut inside = false;
    let mut lines = Vec::new();
    for line in output.lines() {
        if line.starts_with("case\t") {
            inside = line.split('\t').nth(1) == Some(name);
            continue;
        }
        if line.starts_with("#case_end\t") {
            inside = false;
        }
        if inside {
            lines.push(line);
        }
    }
    lines
}

fn step_block<'a>(lines: &[&'a str], label: &str) -> Vec<&'a str> {
    let mut inside = false;
    let mut out = Vec::new();
    for line in lines {
        if line.starts_with("step\t") {
            inside = line.split('\t').nth(1) == Some(label);
            if inside {
                out.push(*line);
            }
            continue;
        }
        if inside {
            if line.starts_with("power\t") {
                break;
            }
            out.push(line);
        }
    }
    out
}

const DISPENSER_CASES: [&str; 2] = ["x-dispenser-empty", "x-dispenser-arrow"];

#[test]
fn dispenser_cases_reproduce_extended_fixture_byte_for_byte() {
    let output = run_ok(INPUT);
    for case in DISPENSER_CASES {
        assert_eq!(
            case_segment(&output, case),
            case_segment(NATIVE, case),
            "dispenser case {case} differs from the frozen native segment"
        );
    }
}

#[test]
fn rising_edge_schedules_delay_four_not_before() {
    let output = run_ok(INPUT);
    let lines = case_block(&output, "x-dispenser-arrow");
    let on = step_block(&lines, "on");
    assert_eq!(
        on.iter()
            .filter(|l| **l == "event\tschedule\t0\t64\t0\t23\t4")
            .count(),
        2,
        "lever notify plus lever self-notify both schedule (deduped)"
    );
    let pump3 = step_block(&lines, "pump3");
    assert!(
        !pump3.iter().any(|l| l.starts_with("event\t")),
        "nothing fires at tick 3"
    );
    let off = step_block(&lines, "off");
    assert!(
        !off.iter().any(|l| l.starts_with("event\tschedule")),
        "falling edge must not schedule"
    );
}

#[test]
fn arrow_fires_one_spawn_and_decrements_slot() {
    let output = run_ok(INPUT);
    let lines = case_block(&output, "x-dispenser-arrow");
    let pump4 = step_block(&lines, "pump4");
    let draws: Vec<_> = pump4
        .iter()
        .filter(|l| l.starts_with("event\tdraw\t"))
        .collect();
    assert_eq!(draws.len(), 1, "one slot-selection draw");
    assert!(draws[0].starts_with("event\tdraw\t31\t"));
    assert!(
        pump4.contains(&"event\tspawn\tsl\t3ff199999999999a\t4050200000000000\t3fe0000000000000")
    );
    assert!(pump4.contains(&"event\tblockfx\t1002\t0\t64\t0\t0"));
    assert!(pump4.contains(&"event\tblockfx\t2000\t0\t64\t0\t5"));
    assert!(lines.contains(&"tiles\t0,64,0:az:262:1:0,-,-,-,-,-,-,-,-"));
}

#[test]
fn empty_dispenser_fires_blockfx_1001_without_rng_or_spawn() {
    let output = run_ok(INPUT);
    let lines = case_block(&output, "x-dispenser-empty");
    let pump4 = step_block(&lines, "pump4");
    assert!(pump4.contains(&"event\tblockfx\t1001\t0\t64\t0\t0"));
    assert!(pump4.contains(&"event\tplayevent\tnull\t1001\t0\t64\t0\t0"));
    assert!(
        !pump4.iter().any(|l| l.starts_with("event\tdraw\t")),
        "empty tile selection consumes no RNG"
    );
    assert!(
        !pump4.iter().any(|l| l.starts_with("event\tspawn\t")),
        "empty dispenser spawns nothing"
    );
    assert!(
        !pump4.iter().any(|l| l.starts_with("event\tblockfx\t2000")),
        "empty dispenser emits no direction blockfx"
    );
}
