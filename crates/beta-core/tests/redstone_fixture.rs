//! Focused redstone checks against the frozen REDSTONE-001-C01 core corpus.
//!
//! The replay test compares the probe output with
//! `tests/fixtures/redstone/native.tsv` byte-for-byte; the remaining tests
//! pin individual native branch outcomes (torch delay, button pulse,
//! plate tokens, repeater delay cycling, atomic rejection). Unit tests
//! alone are not acceptance proof — the byte comparison is.

#[allow(dead_code)]
#[path = "../examples/redstone_probe.rs"]
mod redstone_probe;

use beta_core::redstone::WireNotifySet;

const INPUT: &str = include_str!("../../../tests/fixtures/redstone/input.tsv");
const NATIVE: &str = include_str!("../../../tests/fixtures/redstone/native.tsv");

fn run_ok(input: &str) -> String {
    redstone_probe::run(input.as_bytes()).expect("frozen redstone input runs")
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

#[test]
fn probe_reproduces_c01_core_fixture_byte_for_byte() {
    let output = run_ok(INPUT);
    assert_eq!(output, NATIVE);
    assert_eq!(output.lines().count(), 1113);
}

#[test]
fn torch_turns_off_after_exactly_two_ticks() {
    let output = run_ok(INPUT);
    let lines = case_block(&output, "torch-inversion");
    let pump1 = step_block(&lines, "pump1");
    assert!(
        !pump1.iter().any(|l| l.starts_with("event\tsetblock")),
        "torch must not switch one tick early"
    );
    let pump2 = step_block(&lines, "pump2");
    assert!(pump2.contains(&"event\tsetblock\t1\t64\t0\t75\t1"));
    assert!(pump2.contains(&"event\tschedule\t1\t64\t0\t75\t2"));
}

#[test]
fn repeater_delay_cycles_two_four_eight() {
    let output = run_ok(INPUT);
    let lines = case_block(&output, "repeater-delay-2-4-8");
    assert!(lines.contains(&"event\tschedule\t0\t64\t0\t93\t2"));
    assert!(lines.contains(&"event\tschedule\t0\t64\t0\t93\t4"));
    assert!(lines.contains(&"event\tschedule\t0\t64\t0\t93\t8"));
    // The 94->93 turn-off also reschedules through the queue at its delay.
    assert!(lines.contains(&"event\tschedule\t0\t64\t0\t94\t8"));
}

#[test]
fn button_pulse_lasts_twenty_ticks() {
    let output = run_ok(INPUT);
    let lines = case_block(&output, "button-pulse");
    let press = step_block(&lines, "press");
    assert!(press.contains(&"event\tschedule\t0\t64\t0\t77\t20"));
    let pump20 = step_block(&lines, "pump20");
    assert!(pump20.contains(&"event\tsetmeta\t0\t64\t0\t1"));
    assert!(pump20.contains(
        &"event\tsound\trandom.click\t3fe0000000000000\t4050200000000000\t3fe0000000000000\t3e99999a\t3f000000"
    ));
}

#[test]
fn stone_plate_rejects_player_but_accepts_mob() {
    let output = run_ok(INPUT);
    let lines = case_block(&output, "plate-stone-player-rejected");
    let rejected = step_block(&lines, "player-try");
    assert!(
        rejected
            .iter()
            .any(|l| { l.starts_with("event\tentityquery\ta\tls\tplayer\t0\t") })
    );
    assert!(
        !rejected.iter().any(|l| l.starts_with("event\tsetmeta")),
        "player token must not press a stone plate"
    );
    let pressed = step_block(&lines, "mob-press");
    assert!(pressed.contains(&"event\tsetmeta\t0\t64\t0\t1"));
    assert!(pressed.contains(&"event\tschedule\t0\t64\t0\t70\t20"));
}

#[test]
fn wire_bucket_order_helper_matches_fixture_segment() {
    // button-pulse press flush for wire (1,64,0), additions in sm.a order.
    let mut set = WireNotifySet::new();
    for cell in [
        (1, 64, 0),
        (1, 63, 0),
        (1, 65, 0),
        (0, 64, 0),
        (2, 64, 0),
        (1, 64, -1),
        (1, 64, 1),
    ] {
        set.add(cell);
    }
    assert_eq!(
        set.ordered_cells(),
        vec![
            (1, 65, 0),
            (2, 64, 0),
            (1, 63, 0),
            (1, 64, 1),
            (1, 64, 0),
            (0, 64, 0),
            (1, 64, -1),
        ]
    );
}

#[test]
fn malformed_inputs_are_rejected_atomically() {
    // Unknown block id.
    let unknown = INPUT.replacen("place\t-2\t64\t0\t69\t5", "place\t-2\t64\t0\t200\t5", 1);
    assert!(redstone_probe::run(unknown.as_bytes()).is_err());
    // Noncanonical decimal.
    let noncanonical = INPUT.replacen("seed=4242", "seed=04242", 1);
    assert!(redstone_probe::run(noncanonical.as_bytes()).is_err());
    // Duplicate case name (second case renamed to the first).
    let duplicate = INPUT.replacen("case\twire-weak-through-stone", "case\twire-line-lever", 1);
    assert!(redstone_probe::run(duplicate.as_bytes()).is_err());
    // Late error: corrupt the final case terminator.
    let late = INPUT.replacen(
        "#case_end\tlever-direct-power",
        "#case_end\twire-line-lever",
        1,
    );
    assert!(redstone_probe::run(late.as_bytes()).is_err());
    // Activate on an empty (air) cell inside the domain.
    let air_activate = INPUT.replacen(
        "act\tactivate\t-2\t64\t0\nstep\toff",
        "act\tactivate\t7\t68\t7\nstep\toff",
        1,
    );
    if air_activate != INPUT {
        assert!(redstone_probe::run(air_activate.as_bytes()).is_err());
    }
    // Missing final LF.
    let no_lf = INPUT.trim_end_matches('\n');
    assert!(redstone_probe::run(no_lf.as_bytes()).is_err());
}
