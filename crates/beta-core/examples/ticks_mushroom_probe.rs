//! Strict probe for the frozen TICKS-001-C02 mushroom corpus.
//!
//! Reads `tests/fixtures/ticks_mushroom/input.tsv` from stdin, runs the
//! accepted `beta_core::mushroom_tick` against an in-memory bounded world and
//! writes exactly the native trace rows (`q`/`draw`/`edit`/`state`/`queue`/
//! `summary`) in native order. The input is validated completely before any
//! output is produced; a late error produces empty stdout and a diagnostic on
//! stderr. Unsupported chunk queries are errors, never silent air (height
//! queries outside 0..=127 follow the native `fd.a` bounds and read as 0).

use std::collections::BTreeMap;

use beta_core::java_random::JavaRandom;
use beta_core::mushroom_tick::{MushroomEvent, MushroomWorld, tick};

const MAX_INPUT_BYTES: usize = 8 * 1024 * 1024;
const MAX_CASES: usize = 1024;
const MAX_EDITS: usize = 16;
const MAX_DRAWS: usize = 256;
const CHUNKS_ROW: &str = "chunks\t-1,-1;-1,0;-1,1;0,-1;0,0;0,1;1,-1;1,0;1,1";
type Position = (i32, i32, i32);

#[derive(Debug)]
pub(crate) struct ProbeError(String);

impl std::fmt::Display for ProbeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

fn fail<T>(message: impl Into<String>) -> Result<T, ProbeError> {
    Err(ProbeError(message.into()))
}

fn parse_decimal<T: std::str::FromStr>(value: &str, what: &str) -> Result<T, ProbeError> {
    let canonical = !value.is_empty()
        && value != "-"
        && value
            .strip_prefix('-')
            .map_or(value, |rest| rest)
            .bytes()
            .all(|b| b.is_ascii_digit())
        && !(value.starts_with('0') && value.len() > 1)
        && !(value.starts_with("-0"));
    if !canonical {
        return fail(format!("non-canonical {what}: {value}"));
    }
    value
        .parse()
        .map_err(|_| ProbeError(format!("malformed {what}: {value}")))
}

fn parse_i32(value: &str, what: &str) -> Result<i32, ProbeError> {
    parse_decimal(value, what)
}

fn parse_i64(value: &str, what: &str) -> Result<i64, ProbeError> {
    parse_decimal(value, what)
}

fn parse_u8(value: &str, what: &str) -> Result<u8, ProbeError> {
    parse_decimal(value, what)
}

fn valid_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn field<'a>(fields: &[(&'a str, &'a str)], name: &str) -> Result<&'a str, ProbeError> {
    fields
        .iter()
        .find(|(seen, _)| *seen == name)
        .map(|(_, value)| *value)
        .ok_or_else(|| ProbeError(format!("missing {name} field")))
}

fn parse_coord(value: &str, what: &str) -> Result<Position, ProbeError> {
    let parts: Vec<&str> = value.split(',').collect();
    if parts.len() != 3 {
        return fail(format!("malformed {what}: {value}"));
    }
    Ok((
        parse_i32(parts[0], what)?,
        parse_i32(parts[1], what)?,
        parse_i32(parts[2], what)?,
    ))
}

struct Case {
    name: String,
    seed: i64,
    savelight: u8,
    target: Position,
    blocks: BTreeMap<Position, (u8, u8)>,
}

fn parse_input(bytes: &[u8]) -> Result<Vec<Case>, ProbeError> {
    if bytes.len() > MAX_INPUT_BYTES {
        return fail("mushroom input exceeds size limit");
    }
    let text =
        std::str::from_utf8(bytes).map_err(|_| ProbeError("mushroom input is not UTF-8".into()))?;
    if !text.is_ascii() || text.contains('\r') || !text.ends_with('\n') || text.starts_with('\n') {
        return fail("mushroom input must be ASCII with LF endings and a final LF");
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let rows = &lines[..lines.len() - 1];
    if rows.is_empty() || rows.iter().any(|line| line.is_empty()) {
        return fail("mushroom input has empty rows");
    }
    let mut cases = Vec::new();
    let mut cursor = 0_usize;
    while cursor < rows.len() {
        if cases.len() >= MAX_CASES {
            return fail("too many mushroom cases");
        }
        let line = rows[cursor];
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() != 5 || parts[0] != "case" || !valid_name(parts[1]) {
            return fail(format!("malformed case row {}: {line}", cursor + 1));
        }
        let name = parts[1].to_string();
        if cases.iter().any(|case: &Case| case.name == name) {
            return fail(format!("duplicate mushroom case: {name}"));
        }
        let mut case_fields: Vec<(&str, &str)> = Vec::new();
        for field_text in parts.iter().skip(2) {
            let Some((field_name, value)) = field_text.split_once('=') else {
                return fail(format!("malformed case field: {field_text}"));
            };
            if case_fields.iter().any(|(seen, _)| *seen == field_name) {
                return fail(format!("duplicate case field: {field_name}"));
            }
            case_fields.push((field_name, value));
        }
        if case_fields.len() != 3 {
            return fail(format!("case fields changed in row {}", cursor + 1));
        }
        let seed = parse_i64(field(&case_fields, "seed")?, "seed")?;
        let savelight = parse_u8(field(&case_fields, "savelight")?, "savelight")?;
        if savelight > 15 {
            return fail(format!("savelight outside nibble range in case {name}"));
        }
        let target = parse_coord(field(&case_fields, "target")?, "target")?;
        if !(0..=127).contains(&target.1) {
            return fail(format!("target y outside 0..127 in {name}"));
        }
        cursor += 1;
        if cursor >= rows.len() || rows[cursor] != CHUNKS_ROW {
            return fail(format!("missing or changed chunks row in case {name}"));
        }
        cursor += 1;
        let mut blocks = BTreeMap::new();
        while cursor < rows.len() && rows[cursor].starts_with("block\t") {
            let bparts: Vec<&str> = rows[cursor].split('\t').collect();
            if bparts.len() != 6 {
                return fail(format!("malformed block row in case {name}"));
            }
            let pos = (
                parse_i32(bparts[1], "block x")?,
                parse_i32(bparts[2], "block y")?,
                parse_i32(bparts[3], "block z")?,
            );
            let id = parse_u8(bparts[4], "block id")?;
            let meta = parse_u8(bparts[5], "block meta")?;
            if !(0..=127).contains(&pos.1) || meta > 15 {
                return fail(format!(
                    "block setup outside bounded contract in case {name}"
                ));
            }
            if !(-1..=1).contains(&(pos.0 >> 4)) || !(-1..=1).contains(&(pos.2 >> 4)) {
                return fail(format!("block setup outside storage chunks in case {name}"));
            }
            if blocks.insert(pos, (id, meta)).is_some() {
                return fail(format!("duplicate setup block cell in case {name}"));
            }
            cursor += 1;
        }
        if !matches!(blocks.get(&target).map(|cell| cell.0), Some(39 | 40)) {
            return fail(format!(
                "mushroom target block is not id 39/40 in case {name}"
            ));
        }
        cases.push(Case {
            name,
            seed,
            savelight,
            target,
            blocks,
        });
    }
    if cases.is_empty() {
        return fail("mushroom input has no cases");
    }
    Ok(cases)
}

struct World {
    cells: BTreeMap<Position, (u8, u8)>,
    savelight: u8,
}

impl World {
    fn cell(&self, pos: Position) -> Result<(u8, u8), String> {
        if !(0..=127).contains(&pos.1) {
            return Ok((0, 0));
        }
        if !(-1..=1).contains(&(pos.0 >> 4)) || !(-1..=1).contains(&(pos.2 >> 4)) {
            return Err(format!("unsupported chunk query at {pos:?}"));
        }
        Ok(self.cells.get(&pos).copied().unwrap_or((0, 0)))
    }
}

impl MushroomWorld for World {
    type Error = String;
    fn block_id(&self, pos: Position) -> Result<u8, String> {
        Ok(self.cell(pos)?.0)
    }
    fn is_air(&self, pos: Position) -> Result<bool, String> {
        Ok(self.cell(pos)?.0 == 0)
    }
    fn saved_light(&self, pos: Position) -> Result<u8, String> {
        // Native tl.g only calls fd.m for in-range y; out-of-range reads 0
        // (fd.m clamps), and unsupported chunks stay errors via cell().
        if !(0..=127).contains(&pos.1) {
            return Ok(0);
        }
        self.cell(pos)?;
        Ok(self.savelight)
    }
    fn set_block(&mut self, pos: Position, id: u8) -> Result<bool, String> {
        if !(0..=127).contains(&pos.1)
            || !(-1..=1).contains(&(pos.0 >> 4))
            || !(-1..=1).contains(&(pos.2 >> 4))
            || self.cell(pos)?.0 == id
        {
            return Ok(false);
        }
        self.cells.insert(pos, (id, 0));
        Ok(true)
    }
}

fn format_event(event: &MushroomEvent, out: &mut String) {
    match event {
        MushroomEvent::DrawInt { bound, value } => {
            out.push_str(&format!("draw\tnextInt\t{bound}\t{value}\n"));
        }
        MushroomEvent::IsAir { position, air } => out.push_str(&format!(
            "q\tair\t{}\t{}\t{}\t{}\n",
            position.0,
            position.1,
            position.2,
            u8::from(*air)
        )),
        MushroomEvent::SavedLight { position, value } => out.push_str(&format!(
            "q\tlight\t{}\t{}\t{}\t{value}\n",
            position.0, position.1, position.2
        )),
        MushroomEvent::Block { position, id } => out.push_str(&format!(
            "q\tblock\t{}\t{}\t{}\t{id}\n",
            position.0, position.1, position.2
        )),
        MushroomEvent::SetBlock {
            position,
            id,
            accepted,
        } => out.push_str(&format!(
            "edit\tf\t{}\t{}\t{}\t{id}\t{}\n",
            position.0,
            position.1,
            position.2,
            u8::from(*accepted)
        )),
    }
}

fn run_case(case: &Case, out: &mut String) -> Result<(), ProbeError> {
    let mut world = World {
        cells: case.blocks.clone(),
        savelight: case.savelight,
    };
    let id = world.cell(case.target).map_err(ProbeError)?.0;
    let mut rng = JavaRandom::new(case.seed);
    let outcome = tick(&mut world, case.target, id, &mut rng).map_err(|error| {
        ProbeError(format!(
            "mushroom tick failed in case {}: {error}",
            case.name
        ))
    })?;
    let draws = outcome
        .events
        .iter()
        .filter(|event| matches!(event, MushroomEvent::DrawInt { .. }))
        .count();
    let edits = outcome
        .events
        .iter()
        .filter(|event| matches!(event, MushroomEvent::SetBlock { .. }))
        .count();
    if draws > MAX_DRAWS || edits > MAX_EDITS {
        return fail(format!(
            "mushroom case {} exceeds draw/edit limits",
            case.name
        ));
    }
    for event in &outcome.events {
        format_event(event, out);
    }
    let state: Vec<String> = world
        .cells
        .iter()
        .filter(|(_, cell)| cell.0 != 0)
        .map(|(pos, cell)| format!("{},{},{}={}:{}", pos.0, pos.1, pos.2, cell.0, cell.1))
        .collect();
    if state.is_empty() {
        out.push_str("state\t-\n");
    } else {
        out.push_str(&format!("state\t{}\n", state.join(";")));
    }
    out.push_str("queue\t-\n");
    out.push_str(&format!(
        "summary\tdraws={draws}\tedits={edits}\tqueue_size=0\tqy_f=0\n"
    ));
    Ok(())
}

pub(crate) fn run(bytes: &[u8]) -> Result<String, ProbeError> {
    let cases = parse_input(bytes)?;
    let mut out = String::new();
    for case in &cases {
        run_case(case, &mut out)?;
    }
    Ok(out)
}

fn main() {
    let mut input = Vec::new();
    if let Err(error) = std::io::Read::read_to_end(&mut std::io::stdin(), &mut input) {
        eprintln!("ticks_mushroom_probe: cannot read stdin: {error}");
        std::process::exit(2);
    }
    match run(&input) {
        Ok(output) => {
            use std::io::Write;
            if let Err(error) = std::io::stdout().write_all(output.as_bytes()) {
                eprintln!("ticks_mushroom_probe: cannot write stdout: {error}");
                std::process::exit(2);
            }
        }
        Err(error) => {
            eprintln!("ticks_mushroom_probe: {error}");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INPUT: &str = include_str!("../../../tests/fixtures/ticks_mushroom/input.tsv");

    #[test]
    fn runs_the_frozen_input_without_error() {
        let output = run(INPUT.as_bytes()).expect("frozen mushroom input runs");
        assert!(output.contains("edit\tf\t1\t64\t1\t39\t1\n"));
        assert!(output.contains("edit\tf\t0\t64\t1\t40\t1\n"));
    }

    #[test]
    fn rejects_malformed_and_late_input_without_output() {
        assert!(run(b"").is_err());
        assert!(run(b"case x\tseed=0\n").is_err());
        let without_final_lf = INPUT.strip_suffix('\n').unwrap();
        assert!(run(without_final_lf.as_bytes()).is_err());
        let with_cr = INPUT.replacen('\n', "\r\n", 20);
        assert!(run(with_cr.as_bytes()).is_err());
        let late = format!("{INPUT}bogus\t1\n");
        assert!(run(late.as_bytes()).is_err());
    }
}
