//! Focused random-tick checks against the frozen TICKS-001-C01-R corpus.
//!
//! These are unit-level invariants (the shared LCG chain, bit decoding,
//! callback/draw accounting and RNG snapshot round-trips); byte-exact parity is
//! checked by the `ticks_random_probe` example and the strict parity runner.

use beta_core::java_random::JavaRandom;
use beta_core::random_tick::RandomTickState;

const NATIVE: &str = include_str!("../../../tests/fixtures/ticks_random/native.tsv");

#[derive(Debug, Clone, Copy)]
struct Selection {
    index: usize,
    g_before: i32,
    g_after: i32,
    x: i32,
    y: i32,
    z: i32,
    id: u8,
    tickable: bool,
    callback: bool,
}

#[derive(Debug)]
struct Case {
    name: String,
    cx: i32,
    cz: i32,
    g0: i32,
    seed: i64,
    q: i32,
    selections: Vec<Selection>,
    draws: Vec<(String, String, String, String)>,
    callbacks: Vec<(usize, u8, i32, i32, i32, i32, i32)>,
    state_g: i32,
    state_q: i32,
    state_draws: i32,
}

fn case_from_header(line: &str, seen: &[String]) -> Case {
    let fields: Vec<&str> = line.split('\t').collect();
    let name = fields[1].to_string();
    assert!(!seen.contains(&name), "duplicate case {name}");
    let metadata: std::collections::BTreeMap<&str, &str> = fields[2..]
        .iter()
        .map(|field| field.split_once('=').unwrap())
        .collect();
    let (cx, cz) = metadata["chunk"].split_once(',').unwrap();
    Case {
        name,
        cx: cx.parse().unwrap(),
        cz: cz.parse().unwrap(),
        g0: metadata["g0"].parse().unwrap(),
        seed: metadata["seed"].parse().unwrap(),
        q: metadata["q"].parse().unwrap(),
        selections: Vec::new(),
        draws: Vec::new(),
        callbacks: Vec::new(),
        state_g: 0,
        state_q: 0,
        state_draws: 0,
    }
}

fn parse_cases() -> Vec<Case> {
    let mut cases: Vec<Case> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for line in NATIVE.lines() {
        let mut fields = line.split('\t');
        match fields.next().unwrap() {
            "case" => {
                let case = case_from_header(line, &names);
                names.push(case.name.clone());
                cases.push(case);
            }
            "selection" => {
                let values: Vec<i64> = fields.map(|value| value.parse().unwrap()).collect();
                cases.last_mut().unwrap().selections.push(Selection {
                    index: values[0] as usize,
                    g_before: values[1] as i32,
                    g_after: values[2] as i32,
                    x: values[3] as i32,
                    y: values[4] as i32,
                    z: values[5] as i32,
                    id: values[6] as u8,
                    tickable: values[7] != 0,
                    callback: values[8] != 0,
                });
            }
            "draw" => {
                let values: Vec<&str> = fields.collect();
                cases.last_mut().unwrap().draws.push((
                    values[0].to_string(),
                    values[1].to_string(),
                    values[2].to_string(),
                    values[3].to_string(),
                ));
            }
            "callback" => {
                let values: Vec<i64> = fields.map(|value| value.parse().unwrap()).collect();
                cases.last_mut().unwrap().callbacks.push((
                    values[0] as usize,
                    values[1] as u8,
                    values[2] as i32,
                    values[3] as i32,
                    values[4] as i32,
                    values[5] as i32,
                    values[6] as i32,
                ));
            }
            "state" => {
                let case = cases.last_mut().unwrap();
                for field in fields {
                    let (key, value) = field.split_once('=').unwrap();
                    match key {
                        "g" => case.state_g = value.parse().unwrap(),
                        "q" => case.state_q = value.parse().unwrap(),
                        "draws" => case.state_draws = value.parse().unwrap(),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    cases
}

fn lcg(state: i32) -> i32 {
    state.wrapping_mul(3).wrapping_add(1_013_904_223)
}

#[test]
fn every_selection_follows_the_shared_lcg_and_native_bit_decoding() {
    let cases = parse_cases();
    assert_eq!(cases.len(), 15);
    let mut total = 0;
    for case in &cases {
        assert_eq!(case.selections.len(), 80, "{}", case.name);
        let mut expected = case.selections[0].g_before;
        for (index, selection) in case.selections.iter().enumerate() {
            assert_eq!(selection.index, index, "{}", case.name);
            assert_eq!(selection.g_before, expected, "{} #{index}", case.name);
            let after = lcg(selection.g_before);
            assert_eq!(selection.g_after, after, "{} #{index}", case.name);
            let bits = after >> 2;
            assert_eq!(
                selection.x,
                case.cx.wrapping_mul(16).wrapping_add(bits & 15)
            );
            assert_eq!(
                selection.z,
                case.cz.wrapping_mul(16).wrapping_add((bits >> 8) & 15)
            );
            assert_eq!(selection.y, (bits >> 16) & 127);
            assert!(!selection.callback || selection.tickable);
            expected = after;
            total += 1;
        }
        assert_eq!(case.state_g, expected, "{}", case.name);
        if case.q > 0 {
            assert_eq!(case.state_q, case.q - 1, "{}", case.name);
        }
    }
    assert_eq!(total, 1200);
}

#[test]
fn state_counts_match_draws_and_callback_rows() {
    for case in parse_cases() {
        assert_eq!(case.state_draws as usize, case.draws.len(), "{}", case.name);
        let callback_selections: Vec<usize> = case
            .selections
            .iter()
            .filter(|selection| selection.callback)
            .map(|selection| selection.index)
            .collect();
        let callback_rows: Vec<usize> = case.callbacks.iter().map(|row| row.0).collect();
        assert_eq!(callback_rows, callback_selections, "{}", case.name);
        for &(index, id, x, y, z, before, after) in &case.callbacks {
            let selection = case.selections[index];
            assert_eq!(
                (selection.id, selection.x, selection.y, selection.z),
                (id, x, y, z)
            );
            assert!(0 <= before && before <= after, "{}", case.name);
            assert!(after <= case.state_draws, "{}", case.name);
            let draws = case
                .draws
                .iter()
                .filter(|draw| draw.0 == format!("callback:{index}"))
                .count() as i32;
            assert_eq!(after - before, draws, "{}", case.name);
        }
        for (scope, kind, arg, value) in &case.draws {
            match kind.as_str() {
                "nextInt" => {
                    let bound: i64 = arg.parse().unwrap();
                    let drawn: i64 = value.parse().unwrap();
                    assert!(bound > 0 && (0..bound).contains(&drawn), "{}", case.name);
                }
                "nextFloat" => {
                    assert_eq!(arg, "-");
                    assert_eq!(value.len(), 8);
                    assert!(value.bytes().all(|b| b.is_ascii_hexdigit()));
                }
                other => panic!("unknown draw kind {other}"),
            }
            if let Some(index) = scope.strip_prefix("callback:") {
                let index: usize = index.parse().unwrap();
                assert!(case.selections[index].callback, "{}", case.name);
            } else {
                assert!(
                    matches!(scope.as_str(), "cave" | "lightning" | "rain"),
                    "{}",
                    case.name
                );
            }
        }
    }
}

#[test]
fn lcg_extremes_exercise_arithmetic_shift() {
    let cases = parse_cases();
    let min = cases
        .iter()
        .find(|case| case.name == "lcg-extremes-min")
        .unwrap();
    assert_eq!(min.selections[0].g_before, i32::MIN);
    assert_eq!(min.g0, i32::MIN);
    let after = lcg(i32::MIN);
    assert_eq!(min.selections[0].g_after, after);
    let bits = after >> 2;
    assert!(bits < 0, "arithmetic shift must keep the sign");
    assert_eq!(bits & 15, min.selections[0].x.rem_euclid(16));
    // A logical shift would decode different coordinates for this state.
    let logical = ((after as u32) >> 2) as i32;
    assert_ne!(logical, bits);
    let states: Vec<i32> = cases
        .iter()
        .filter(|case| case.name.starts_with("lcg-extremes-"))
        .map(|case| case.g0)
        .collect();
    assert_eq!(states, vec![i32::MIN, i32::MAX, 0, -1]);
}

#[test]
fn random_tick_state_snapshot_round_trips() {
    for case in parse_cases() {
        let mut state = RandomTickState::new(case.g0, case.q, JavaRandom::new(case.seed));
        for _ in 0..5 {
            state.rng.next_int();
        }
        let snapshot = state.snapshot();
        let mut restored = RandomTickState::new(0, 0, JavaRandom::new(0));
        restored.restore(snapshot);
        assert_eq!(restored, state, "{}", case.name);
        for _ in 0..8 {
            assert_eq!(restored.rng.next_int(), state.rng.next_int());
        }
    }
}
