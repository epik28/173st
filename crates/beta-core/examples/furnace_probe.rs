//! Strict stdin/stdout probe for the frozen native furnace corpus.
//!
//! Input is exactly `tests/fixtures/furnace/input.tsv` (header plus one case
//! per row). Output is the ordered per-tick record rows parsed by
//! `tools/parity/furnace_run.py`, byte-for-byte in the frozen `native.tsv`
//! format. All rows are accumulated before a single byte reaches stdout: any
//! validation or decision error leaves stdout empty and reports on stderr.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::{self, Read, Write};

use beta_core::furnace::{
    FURNACE_SLOT_COUNT, FurnaceEvent, FurnaceStack, FurnaceState, FurnaceWorld, can_smelt, tick,
};

const HEADER: &str = "case\tburn\tcook\tcurrent_burn\tslot0\tslot1\tslot2\tremote\tticks";
const NATIVE_HEADER: &str = concat!(
    "case\ttick\tburn_before\tburn_after\tcook_before\tcook_after\t",
    "current_before\tcurrent_after\t",
    "slot0_before\tslot0_after\tslot1_before\tslot1_after\t",
    "slot2_before\tslot2_after\tcan_before\tcan_after\tevents"
);
/// Native block IDs of the idle and active furnace, and the metadata the
/// tracked oracle world reports for every furnace position.
const FURNACE_IDLE: u16 = 61;
const FURNACE_ACTIVE: u16 = 62;
const TRACKED_METADATA: u8 = 2;

const MAX_INPUT_BYTES: usize = 1 << 20;
const MAX_CASES: usize = 1024;
const MAX_TICKS_PER_CASE: i32 = 100_000;
const MAX_TOTAL_TICKS: i64 = 100_000;
const MAX_CASE_NAME: usize = 64;

#[derive(Debug)]
struct ProbeError(String);

impl From<String> for ProbeError {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for ProbeError {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

fn main() {
    match run() {
        Ok(output) => {
            let stdout = io::stdout();
            let mut handle = stdout.lock();
            if handle.write_all(output.as_bytes()).is_err() {
                std::process::exit(1);
            }
        }
        Err(error) => {
            eprintln!("furnace_probe: {}", error.0);
            std::process::exit(1);
        }
    }
}

fn run() -> Result<String, ProbeError> {
    let mut raw = Vec::new();
    io::stdin()
        .take((MAX_INPUT_BYTES + 1) as u64)
        .read_to_end(&mut raw)
        .map_err(|error| ProbeError(format!("stdin: {error}")))?;
    parse_and_render(&raw)
}

struct Case {
    name: String,
    state: FurnaceState,
    remote: bool,
    ticks: i32,
}

fn parse_and_render(raw: &[u8]) -> Result<String, ProbeError> {
    if raw.is_empty() {
        return Err("empty input".into());
    }
    if raw.len() > MAX_INPUT_BYTES {
        return Err(format!("input exceeds {MAX_INPUT_BYTES} bytes").into());
    }
    if raw.last() != Some(&b'\n') {
        return Err("input must end with LF".into());
    }
    for &byte in raw {
        if byte != b'\n' && byte != b'\t' && !(0x20..=0x7e).contains(&byte) {
            return Err(format!("non-ASCII or control byte 0x{byte:02x}").into());
        }
    }
    let text = std::str::from_utf8(raw).map_err(|error| ProbeError(format!("utf8: {error}")))?;
    let mut lines = text.split_terminator('\n');
    let header = lines.next().ok_or("missing header")?;
    if header != HEADER {
        return Err(format!("header must be {HEADER:?}").into());
    }
    let mut cases = Vec::new();
    let mut names = BTreeSet::new();
    let mut total_ticks = 0_i64;
    for (index, line) in lines.enumerate() {
        let line_number = index + 2;
        if line.is_empty() {
            return Err(format!("blank row at line {line_number}").into());
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 9 {
            return Err(format!("line {line_number}: expected 9 fields").into());
        }
        let name = parse_case_name(fields[0], line_number)?;
        if !names.insert(name.to_owned()) {
            return Err(format!("line {line_number}: duplicate case {name:?}").into());
        }
        let burn = canonical_i32(fields[1], "burn")?;
        let cook = canonical_i32(fields[2], "cook")?;
        let current = canonical_i32(fields[3], "current_burn")?;
        let mut slots = [None; FURNACE_SLOT_COUNT];
        for (slot, token) in slots.iter_mut().zip(&fields[4..7]) {
            *slot = parse_stack(token)?;
        }
        let remote = match fields[7] {
            "0" => false,
            "1" => true,
            other => {
                return Err(
                    format!("line {line_number}: remote must be 0 or 1, got {other:?}").into(),
                );
            }
        };
        let ticks = canonical_i32(fields[8], "ticks")?;
        if ticks > MAX_TICKS_PER_CASE {
            return Err(
                format!("line {line_number}: ticks {ticks} exceeds {MAX_TICKS_PER_CASE}").into(),
            );
        }
        total_ticks += i64::from(ticks);
        if total_ticks > MAX_TOTAL_TICKS {
            return Err(format!("total ticks exceed {MAX_TOTAL_TICKS}").into());
        }
        let state = FurnaceState::new(slots, burn, current, cook)
            .map_err(|error| ProbeError(format!("line {line_number}: {error}")))?;
        cases.push(Case {
            name: name.to_owned(),
            state,
            remote,
            ticks,
        });
        if cases.len() > MAX_CASES {
            return Err(format!("more than {MAX_CASES} cases").into());
        }
    }
    render(&cases)
}

fn parse_case_name(token: &str, line: usize) -> Result<&str, ProbeError> {
    if token.is_empty()
        || token.len() > MAX_CASE_NAME
        || !token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
    {
        return Err(format!("line {line}: invalid case name {token:?}").into());
    }
    Ok(token)
}

fn canonical_u64(token: &str, field: &str) -> Result<u64, ProbeError> {
    if token.is_empty() || !token.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!("{field}: expected non-negative decimal, got {token:?}").into());
    }
    let value: u64 = token
        .parse()
        .map_err(|_| ProbeError(format!("{field}: {token:?} is out of range")))?;
    if value.to_string() != token {
        return Err(format!("{field}: non-canonical integer {token:?}").into());
    }
    Ok(value)
}

fn canonical_i32(token: &str, field: &str) -> Result<i32, ProbeError> {
    let value = canonical_u64(token, field)?;
    i32::try_from(value).map_err(|_| ProbeError(format!("{field}: {token:?} exceeds i32")))
}

fn parse_stack(token: &str) -> Result<Option<FurnaceStack>, ProbeError> {
    if token == "-" {
        return Ok(None);
    }
    let fields: Vec<&str> = token.split(',').collect();
    if fields.len() != 3 {
        return Err(format!("stack must be id,count,damage or -, got {token:?}").into());
    }
    let id = u16::try_from(canonical_u64(fields[0], "stack id")?)
        .map_err(|_| ProbeError("stack id exceeds u16".into()))?;
    let count = u8::try_from(canonical_u64(fields[1], "stack count")?)
        .map_err(|_| ProbeError("stack count exceeds u8".into()))?;
    let damage = u16::try_from(canonical_u64(fields[2], "stack damage")?)
        .map_err(|_| ProbeError("stack damage exceeds u16".into()))?;
    FurnaceStack::new(id, count, damage)
        .map(Some)
        .map_err(|error| ProbeError(format!("stack {token:?}: {error}")))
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
    let mut parts = Vec::new();
    for event in events {
        match event {
            FurnaceEvent::Lit(true) => parts.push(format!(
                "set_block={FURNACE_ACTIVE};set_meta={TRACKED_METADATA};set_te"
            )),
            FurnaceEvent::Lit(false) => parts.push(format!(
                "set_block={FURNACE_IDLE};set_meta={TRACKED_METADATA};set_te"
            )),
            FurnaceEvent::MarkDirty => parts.push("mark_dirty".to_owned()),
        }
    }
    parts.join(";")
}

fn render(cases: &[Case]) -> Result<String, ProbeError> {
    let mut output = String::new();
    output.push_str(NATIVE_HEADER);
    output.push('\n');
    for case in cases {
        let mut state = case.state.clone();
        let world = FurnaceWorld {
            remote: case.remote,
        };
        for tick_index in 1..=case.ticks {
            let before = state.clone();
            let result = tick(&mut state, world);
            let can_before = can_smelt(&before);
            let can_after = can_smelt(&state);
            writeln!(
                output,
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                case.name,
                tick_index,
                before.burn_time(),
                state.burn_time(),
                before.cook_time(),
                state.cook_time(),
                before.current_item_burn_time(),
                state.current_item_burn_time(),
                format_stack(before.slot(0)),
                format_stack(state.slot(0)),
                format_stack(before.slot(1)),
                format_stack(state.slot(1)),
                format_stack(before.slot(2)),
                format_stack(state.slot(2)),
                u8::from(can_before),
                u8::from(can_after),
                format_events(&result.events),
            )
            .map_err(|error| ProbeError(format!("output: {error}")))?;
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE_CASE: &str = concat!(
        "case\tburn\tcook\tcurrent_burn\tslot0\tslot1\tslot2\tremote\tticks\n",
        "lit_on\t0\t0\t0\t15,1,0\t263,1,0\t-\t0\t1\n"
    );

    #[test]
    fn one_lit_tick_matches_the_frozen_record_format() {
        let output = parse_and_render(ONE_CASE.as_bytes()).unwrap();
        let expected = concat!(
            "case\ttick\tburn_before\tburn_after\tcook_before\tcook_after\t",
            "current_before\tcurrent_after\t",
            "slot0_before\tslot0_after\tslot1_before\tslot1_after\t",
            "slot2_before\tslot2_after\tcan_before\tcan_after\tevents\n",
            "lit_on\t1\t0\t1600\t0\t1\t0\t1600\t15,1,0\t15,1,0\t263,1,0\t-\t-\t-\t1\t1\t",
            "set_block=62;set_meta=2;set_te;mark_dirty\n"
        );
        assert_eq!(output, expected);
    }

    #[test]
    fn remote_case_only_decrements_burn() {
        let input = concat!(
            "case\tburn\tcook\tcurrent_burn\tslot0\tslot1\tslot2\tremote\tticks\n",
            "remote\t10\t5\t1600\t15,1,0\t263,1,0\t-\t1\t1\n"
        );
        let output = parse_and_render(input.as_bytes()).unwrap();
        assert!(output.contains(
            "remote\t1\t10\t9\t5\t5\t1600\t1600\t15,1,0\t15,1,0\t263,1,0\t263,1,0\t-\t-\t1\t1\t-\n"
        ));
    }

    #[test]
    fn late_error_produces_no_output() {
        let input = concat!(
            "case\tburn\tcook\tcurrent_burn\tslot0\tslot1\tslot2\tremote\tticks\n",
            "ok\t0\t0\t0\t15,1,0\t263,1,0\t-\t0\t1\n",
            "bad\t0\t0\t0\t15,1,0\t263,1,0\t-\t0\n"
        );
        assert!(parse_and_render(input.as_bytes()).is_err());
    }

    #[test]
    fn rejects_malformed_input() {
        for input in [
            "",
            "case\tburn\n",
            &format!("{ONE_CASE}lit_on\t0\t0\t0\t-\t-\t-\t0\t1\n"),
            &format!("{ONE_CASE}extra\t01\t0\t0\t-\t-\t-\t0\t1\n"),
            &format!("{ONE_CASE}extra\t0\t0\t0\t265,1,40000\t-\t-\t0\t1\n"),
            &format!("{ONE_CASE}extra\t0\t0\t0\t-\t-\t-\t2\t1\n"),
            &format!("{ONE_CASE}extra\t0\t0\t0\t-\t-\t-\t0\t100001\n"),
        ] {
            assert!(parse_and_render(input.as_bytes()).is_err(), "{input:?}");
        }
        let no_lf = ONE_CASE.trim_end_matches('\n');
        assert!(parse_and_render(no_lf.as_bytes()).is_err());
    }
}
