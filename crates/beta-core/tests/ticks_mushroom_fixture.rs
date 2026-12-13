//! Focused mushroom checks against the frozen TICKS-001-C02 corpus.
//!
//! The replay test compares the probe output with every native record row of
//! `tests/fixtures/ticks_mushroom/native.tsv` byte-for-byte; the remaining
//! tests pin the native branch outcomes of the individual frozen scenarios.

#[allow(dead_code)]
#[path = "../examples/ticks_mushroom_probe.rs"]
mod ticks_mushroom_probe;

const INPUT: &str = include_str!("../../../tests/fixtures/ticks_mushroom/input.tsv");
const NATIVE: &str = include_str!("../../../tests/fixtures/ticks_mushroom/native.tsv");

fn expected_records() -> String {
    let mut out = String::new();
    for line in NATIVE.lines() {
        if ["q\t", "draw\t", "edit\t", "state\t", "queue\t", "summary\t"]
            .iter()
            .any(|prefix| line.starts_with(prefix))
        {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn case_lines(name: &str) -> Vec<&str> {
    let mut inside = false;
    let mut lines = Vec::new();
    for line in NATIVE.lines() {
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

fn has_line(lines: &[&str], prefix: &str) -> bool {
    lines.iter().any(|line| line.starts_with(prefix))
}

fn count_prefix(lines: &[&str], prefix: &str) -> usize {
    lines.iter().filter(|line| line.starts_with(prefix)).count()
}

#[test]
fn probe_reproduces_every_frozen_native_record_byte_for_byte() {
    let output = ticks_mushroom_probe::run(INPUT.as_bytes()).expect("frozen mushroom input runs");
    let expected = expected_records();
    assert_eq!(output, expected);
    assert_eq!(output.lines().count(), 77);
}

#[test]
fn both_mushroom_ids_spread_with_dead_recompute_draws() {
    let brown = case_lines("mushroom-spread-39");
    assert!(has_line(&brown, "edit\tf\t1\t64\t1\t39\t1"));
    // gate + 4 target draws + 2 dead recompute draws.
    assert_eq!(count_prefix(&brown, "draw\t"), 7);
    let red = case_lines("mushroom-spread-40");
    assert!(has_line(&red, "edit\tf\t0\t64\t1\t40\t1"));
}

#[test]
fn gate_light_opacity_and_bounds_outcomes_match_native() {
    let noop = case_lines("mushroom-noop");
    assert_eq!(count_prefix(&noop, "draw\t"), 1);
    assert_eq!(count_prefix(&noop, "edit\t"), 0);
    let light = case_lines("mushroom-light-ban");
    assert!(has_line(&light, "q\tlight\t1\t64\t1\t13"));
    // Light >= 13 short-circuits before the below-block query.
    assert_eq!(count_prefix(&light, "q\tblock\t"), 0);
    assert_eq!(count_prefix(&light, "edit\t"), 0);
    let opacity = case_lines("mushroom-opacity-ban");
    assert!(has_line(&opacity, "q\tblock\t1\t63\t1\t0"));
    assert_eq!(count_prefix(&opacity, "edit\t"), 0);
    let occupied = case_lines("mushroom-target-occupied");
    assert!(has_line(&occupied, "q\tair\t1\t64\t0\t0"));
    assert_eq!(count_prefix(&occupied, "edit\t"), 0);
    let boundary = case_lines("mushroom-y-boundary");
    assert!(has_line(&boundary, "q\tair\t0\t128\t1\t1"));
    // y >= 128 fails tl.g before any light or below-block query.
    assert_eq!(count_prefix(&boundary, "q\tlight\t"), 0);
    assert_eq!(count_prefix(&boundary, "q\tblock\t"), 0);
}
