//! Focused fire-block checks against the frozen TICKS-001-C02 corpus.
//!
//! The replay test compares the probe output with every native record row of
//! `tests/fixtures/ticks_fire/native.tsv` byte-for-byte; the remaining tests
//! pin the native branch outcomes of the individual frozen scenarios.

#[allow(dead_code)]
#[path = "../examples/ticks_fire_probe.rs"]
mod ticks_fire_probe;

use beta_core::fire_block::{FireWorld, tick};
use beta_core::java_random::JavaRandom;

const INPUT: &str = include_str!("../../../tests/fixtures/ticks_fire/input.tsv");
const NATIVE: &str = include_str!("../../../tests/fixtures/ticks_fire/native.tsv");

fn expected_records() -> String {
    let mut out = String::new();
    for line in NATIVE.lines() {
        if [
            "q\t",
            "draw\t",
            "edit\t",
            "schedule\t",
            "tnt\t",
            "sound\t",
            "particle\t",
            "state\t",
            "queue\t",
            "summary\t",
        ]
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

fn state_line<'a>(lines: &[&'a str]) -> &'a str {
    lines
        .iter()
        .find(|line| line.starts_with("state\t"))
        .expect("state row")
}

#[test]
fn probe_reproduces_every_frozen_native_record_byte_for_byte() {
    let output = ticks_fire_probe::run(INPUT.as_bytes()).expect("frozen fire input runs");
    let expected = expected_records();
    assert_eq!(output, expected);
    assert_eq!(output.lines().count(), 3254);
}

#[test]
fn idle_and_no_support_outcomes_match_native() {
    // meta0 on stone: below is normal and meta <= 3, so the fire survives.
    let idle0 = case_lines("idle-meta0");
    assert_eq!(state_line(&idle0), "state\t0,63,0=1:0;0,64,0=51:0");
    assert!(has_line(&idle0, "queue\t0:64:0:51:1040:0"));
    // meta15: no ageing draw, and the burnout check removes the fire.
    let idle15 = case_lines("idle-meta15");
    assert_eq!(state_line(&idle15), "state\t0,63,0=1:0");
    assert_eq!(count_prefix(&idle15, "draw\t"), 0);
    assert!(has_line(&idle15, "edit\tf\t0\t64\t0\t0\t1"));
    // No support: removed at entry, still aged and scheduled, removed again.
    let unsupported = case_lines("no-support");
    assert_eq!(state_line(&unsupported), "state\t-");
    assert_eq!(count_prefix(&unsupported, "edit\tf\t"), 2);
    assert!(has_line(&unsupported, "queue\t0:64:0:51:1040:0"));
}

#[test]
fn rain_and_netherrack_branches_match_native() {
    let exposed = case_lines("rain-exposed");
    assert_eq!(count_prefix(&exposed, "schedule\t"), 0);
    assert_eq!(count_prefix(&exposed, "draw\t"), 0);
    assert!(has_line(&exposed, "edit\tf\t0\t64\t0\t0\t1"));
    // Netherrack: the rain branch is skipped entirely (no raining query).
    let netherrack = case_lines("infinite-burn-netherrack");
    assert_eq!(count_prefix(&netherrack, "q\training\t"), 0);
    assert!(has_line(&netherrack, "queue\t0:64:0:51:1040:0"));
}

#[test]
fn spread_schedule_and_animate_outcomes_match_native() {
    let spread = case_lines("spread-into-air");
    assert!(
        has_line(&spread, "edit\tb\t-1\t65\t0\t51\t0\t1"),
        "triple-loop placement into air"
    );
    let wood = case_lines("burnable-wood-meta7");
    assert!(
        has_line(&wood, "edit\tb\t1\t64\t0\t51\t7\t1"),
        "directional spread onto wood"
    );
    // Loaded edge: scheduling is rejected by the area check, sequence spent.
    let edge = case_lines("loaded-edge");
    assert!(has_line(&edge, "queue\t-"));
    assert!(has_line(
        &edge,
        "summary\tdraws=11\tedits=1\tqueue_size=0\tqy_f=1"
    ));
    let smoke = case_lines("animate-support-smoke");
    assert_eq!(count_prefix(&smoke, "particle\t"), 3);
    let sound = case_lines("animate-free-sound");
    assert_eq!(count_prefix(&sound, "sound\t"), 1);
    assert_eq!(count_prefix(&sound, "particle\t"), 0);
}

struct FailingWorld;

impl FireWorld for FailingWorld {
    type Error = String;
    fn block_id(&self, _pos: (i32, i32, i32)) -> Result<u8, String> {
        Err("unsupported chunk".into())
    }
    fn metadata(&self, _pos: (i32, i32, i32)) -> Result<u8, String> {
        Ok(0)
    }
    fn set_metadata(&mut self, _pos: (i32, i32, i32), _metadata: u8) -> Result<bool, String> {
        Ok(true)
    }
    fn set_block(&mut self, _pos: (i32, i32, i32), _id: u8) -> Result<bool, String> {
        Ok(true)
    }
    fn set_block_and_metadata(
        &mut self,
        _pos: (i32, i32, i32),
        _id: u8,
        _metadata: u8,
    ) -> Result<bool, String> {
        Ok(true)
    }
    fn schedule(&mut self, _pos: (i32, i32, i32), _id: u8, _delay: i32) -> Result<(), String> {
        Ok(())
    }
    fn is_air(&self, _pos: (i32, i32, i32)) -> Result<bool, String> {
        Ok(true)
    }
    fn is_normal_cube(&self, _pos: (i32, i32, i32)) -> Result<bool, String> {
        Ok(false)
    }
    fn is_raining(&self) -> Result<bool, String> {
        Ok(false)
    }
    fn can_lightning_strike_at(&self, _pos: (i32, i32, i32)) -> Result<bool, String> {
        Ok(false)
    }
    fn prime_tnt(&mut self, _pos: (i32, i32, i32)) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn unsupported_world_query_is_an_error_not_air() {
    let mut world = FailingWorld;
    let mut rng = JavaRandom::new(1);
    assert_eq!(
        tick(&mut world, (0, 64, 0), &mut rng),
        Err("unsupported chunk".to_string())
    );
}
