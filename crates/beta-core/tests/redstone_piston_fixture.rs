//! Focused piston checks against the frozen REDSTONE-001-C01
//! extended corpus (`x-piston-*` cases).
//!
//! The case-segment tests compare the probe output with
//! `tests/fixtures/redstone_extended/native.tsv` byte-for-byte for
//! each piston case; the remaining tests pin the native branch
//! outcomes (12-block limit, obsidian refusal, sticky pull
//! transient, blockEvent types and sounds, atomic rejection).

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

const PISTON_CASES: [&str; 4] = [
    "x-piston-push",
    "x-piston-sticky-pull",
    "x-piston-limit13",
    "x-piston-obsidian",
];

#[test]
fn piston_cases_reproduce_extended_fixture_byte_for_byte() {
    let output = run_ok(INPUT);
    for case in PISTON_CASES {
        assert_eq!(
            case_segment(&output, case),
            case_segment(NATIVE, case),
            "piston case {case} differs from the frozen native segment"
        );
    }
}

#[test]
fn extend_and_retract_use_blockevent_types_zero_and_one() {
    let output = run_ok(INPUT);
    let lines = case_block(&output, "x-piston-push");
    let extend = step_block(&lines, "extend");
    assert!(extend.contains(&"event\tblockevent\t0\t64\t0\t0\t5"));
    assert!(extend.contains(&"event\ttileset\t1\t64\t0\tuk\t34\t5\t5\t1\t0\t00000000\t00000000"));
    assert!(extend.contains(&"event\ttileset\t2\t64\t0\tuk\t1\t0\t5\t1\t0\t00000000\t00000000"));
    assert!(
        extend
            .iter()
            .any(|l| l.starts_with("event\tsound\ttile.piston.out\t"))
    );
    let retract = step_block(&lines, "retract");
    assert!(retract.contains(&"event\tblockevent\t0\t64\t0\t1\t5"));
    assert!(retract.contains(&"event\tremovetile\t1\t64\t0\tuk"));
    assert!(retract.contains(&"event\ttileset\t0\t64\t0\tuk\t33\t5\t5\t0\t1\t00000000\t00000000"));
    assert!(
        retract
            .iter()
            .any(|l| l.starts_with("event\tsound\ttile.piston.in\t"))
    );
}

#[test]
fn sticky_pull_leaves_pulled_block_tile_at_head() {
    let output = run_ok(INPUT);
    let lines = case_block(&output, "x-piston-sticky-pull");
    let retract = step_block(&lines, "retract");
    assert!(retract.contains(&"event\ttileset\t1\t64\t0\tuk\t1\t0\t5\t0\t0\t00000000\t00000000"));
    assert!(retract.contains(&"event\tsetblock\t2\t64\t0\t0\t0"));
    assert!(
        retract
            .iter()
            .any(|l| l.starts_with("event\tsound\ttile.piston.in\t3ff8000000000000\t"))
    );
    assert!(lines.iter().any(|l| {
        l.starts_with("tiles\t0,64,0:uk:29:5:5:0:1:") && l.contains("1,64,0:uk:1:0:5:0:0:")
    }));
}

#[test]
fn thirteen_blocks_and_obsidian_refuse_twelve_push() {
    let output = run_ok(INPUT);

    let limit = case_block(&output, "x-piston-limit13");
    let blocked = step_block(&limit, "blocked13");
    assert!(
        !blocked.iter().any(|l| l.starts_with("event\tblockevent")),
        "13 blocks must refuse without a blockEvent"
    );
    let push12 = step_block(&limit, "push12");
    assert!(push12.contains(&"event\tblockevent\t-6\t64\t0\t0\t5"));
    assert_eq!(
        push12
            .iter()
            .filter(|l| l.starts_with("event\ttileset\t"))
            .count(),
        13,
        "12 pushed blocks plus the head tile"
    );

    let obsidian = case_block(&output, "x-piston-obsidian");
    let blocked_obsidian = step_block(&obsidian, "blocked");
    assert!(
        !blocked_obsidian
            .iter()
            .any(|l| l.starts_with("event\tblockevent")),
        "obsidian must refuse without a blockEvent"
    );
    let pushed = step_block(&obsidian, "push");
    assert!(pushed.contains(&"event\tblockevent\t0\t64\t0\t0\t5"));
}

#[test]
fn malformed_extended_inputs_are_rejected_atomically() {
    let unknown = INPUT.replacen("place\t1\t64\t0\t49\t0", "place\t1\t64\t0\t200\t0", 1);
    assert!(redstone_probe::run(unknown.as_bytes()).is_err());
    let late = INPUT.replacen("#case_end\tx-button-wall", "#case_end\tx-piston-push", 1);
    assert!(redstone_probe::run(late.as_bytes()).is_err());
}
