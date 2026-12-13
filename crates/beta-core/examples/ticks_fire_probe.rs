//! Strict probe for the frozen TICKS-001-C02 fire corpus.
//!
//! Reads `tests/fixtures/ticks_fire/input.tsv` from stdin, runs the accepted
//! `beta_core::fire_block` tick/animate against an in-memory bounded world and
//! writes exactly the native trace rows (`q`/`draw`/`edit`/`schedule`/
//! `sound`/`particle`/`state`/`queue`/`summary`) in native order. The input is
//! validated completely before any output is produced; a late error produces
//! empty stdout and a diagnostic on stderr. Unsupported chunk queries are
//! errors, never silent air (height queries outside 0..=127 follow the native
//! `fd.a`/`fd.e` bounds and read as 0).

use std::collections::{BTreeMap, BTreeSet};

use beta_core::fire_block::{FireAnimateWorld, FireEvent, FireWorld, animate, tick};
use beta_core::java_random::JavaRandom;
use beta_core::tick_queue::{ScheduleContext, TickQueue};

const MAX_INPUT_BYTES: usize = 8 * 1024 * 1024;
const MAX_CASES: usize = 1024;
const MAX_EDITS: usize = 256;
const MAX_DRAWS: usize = 4096;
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

fn fields<'a>(line: &'a str, what: &str) -> Result<Vec<(&'a str, &'a str)>, ProbeError> {
    let mut result = Vec::new();
    // Skip the `case` tag and the case-name column.
    for field in line.split('\t').skip(2) {
        let Some((name, value)) = field.split_once('=') else {
            return fail(format!("malformed {what} field: {field}"));
        };
        if result.iter().any(|(seen, _)| *seen == name) {
            return fail(format!("duplicate {what} field: {name}"));
        }
        result.push((name, value));
    }
    Ok(result)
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

fn parse_chunks(value: &str, what: &str) -> Result<Vec<(i32, i32)>, ProbeError> {
    if value.is_empty() {
        return fail(format!("empty {what}"));
    }
    let mut chunks = Vec::new();
    for piece in value.split(';') {
        let parts: Vec<&str> = piece.split(',').collect();
        if parts.len() != 2 {
            return fail(format!("malformed {what}: {value}"));
        }
        let chunk = (parse_i32(parts[0], what)?, parse_i32(parts[1], what)?);
        if !(-1..=1).contains(&chunk.0) || !(-1..=1).contains(&chunk.1) {
            return fail(format!("{what} outside bounded storage range: {value}"));
        }
        chunks.push(chunk);
    }
    let sorted: BTreeSet<(i32, i32)> = chunks.iter().copied().collect();
    if sorted.len() != chunks.len() || chunks.to_vec() != sorted.into_iter().collect::<Vec<_>>() {
        return fail(format!("{what} is not strictly sorted/unique: {value}"));
    }
    Ok(chunks)
}

fn parse_cells(value: &str, what: &str) -> Result<Vec<Position>, ProbeError> {
    if value == "-" {
        return Ok(Vec::new());
    }
    if value.is_empty() {
        return fail(format!("empty {what}"));
    }
    let mut cells = Vec::new();
    for piece in value.split(';') {
        cells.push(parse_coord(piece, what)?);
    }
    let sorted: BTreeSet<Position> = cells.iter().copied().collect();
    if sorted.len() != cells.len() || cells != sorted.into_iter().collect::<Vec<_>>() {
        return fail(format!("{what} is not strictly sorted/unique: {value}"));
    }
    Ok(cells)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Tick,
    Animate,
}

struct Case {
    name: String,
    seed: i64,
    time: i64,
    raining: bool,
    action: Action,
    target: Position,
    chunks: BTreeSet<(i32, i32)>,
    loaded: BTreeSet<(i32, i32)>,
    blocks: BTreeMap<Position, (u8, u8)>,
    exposed: BTreeSet<Position>,
}

fn parse_input(bytes: &[u8]) -> Result<Vec<Case>, ProbeError> {
    if bytes.len() > MAX_INPUT_BYTES {
        return fail("fire input exceeds size limit");
    }
    let text =
        std::str::from_utf8(bytes).map_err(|_| ProbeError("fire input is not UTF-8".into()))?;
    if !text.is_ascii() || text.contains('\r') || !text.ends_with('\n') || text.starts_with('\n') {
        return fail("fire input must be ASCII with LF endings and a final LF");
    }
    let lines: Vec<&str> = text.split('\n').collect();
    // Final element is the empty remainder after the final LF.
    let rows = &lines[..lines.len() - 1];
    if rows.is_empty() || rows.iter().any(|line| line.is_empty()) {
        return fail("fire input has empty rows");
    }
    let mut cases = Vec::new();
    let mut cursor = 0_usize;
    while cursor < rows.len() {
        if cases.len() >= MAX_CASES {
            return fail("too many fire cases");
        }
        let line = rows[cursor];
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() != 7 || parts[0] != "case" || !valid_name(parts[1]) {
            return fail(format!("malformed case row {}: {line}", cursor + 1));
        }
        let name = parts[1].to_string();
        if cases.iter().any(|case: &Case| case.name == name) {
            return fail(format!("duplicate fire case: {name}"));
        }
        let case_fields = fields(line, "case")?;
        if case_fields.len() != 5 {
            return fail(format!("case fields changed in row {}", cursor + 1));
        }
        let seed = parse_i64(field(&case_fields, "seed")?, "seed")?;
        let time = parse_i64(field(&case_fields, "time")?, "time")?;
        let raining = match field(&case_fields, "raining")? {
            "0" => false,
            "1" => true,
            other => return fail(format!("malformed raining: {other}")),
        };
        let action = match field(&case_fields, "action")? {
            "tick" => Action::Tick,
            "animate" => Action::Animate,
            other => return fail(format!("malformed action: {other}")),
        };
        let target = parse_coord(field(&case_fields, "target")?, "target")?;
        if !(0..=127).contains(&target.1) {
            return fail(format!("target y outside 0..127 in {name}"));
        }
        cursor += 1;
        if cursor >= rows.len() || !rows[cursor].starts_with("chunks\t") {
            return fail(format!("missing chunks row in case {name}"));
        }
        let chunks: BTreeSet<(i32, i32)> =
            parse_chunks(rows[cursor].split('\t').nth(1).unwrap_or(""), "chunks")?
                .into_iter()
                .collect();
        if rows[cursor].split('\t').count() != 2 {
            return fail(format!("malformed chunks row in case {name}"));
        }
        cursor += 1;
        if cursor >= rows.len() || !rows[cursor].starts_with("loaded\t") {
            return fail(format!("missing loaded row in case {name}"));
        }
        let loaded: BTreeSet<(i32, i32)> =
            parse_chunks(rows[cursor].split('\t').nth(1).unwrap_or(""), "loaded")?
                .into_iter()
                .collect();
        if rows[cursor].split('\t').count() != 2 {
            return fail(format!("malformed loaded row in case {name}"));
        }
        if !loaded.is_subset(&chunks) {
            return fail(format!(
                "loaded chunks are not a subset of storage chunks in {name}"
            ));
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
            if !(0..=127).contains(&pos.1) || id == 46 || meta > 15 {
                return fail(format!(
                    "block setup outside bounded contract in case {name}"
                ));
            }
            if !chunks.contains(&(pos.0 >> 4, pos.2 >> 4)) {
                return fail(format!("block setup outside storage chunks in case {name}"));
            }
            if blocks.insert(pos, (id, meta)).is_some() {
                return fail(format!("duplicate setup block cell in case {name}"));
            }
            cursor += 1;
        }
        if cursor >= rows.len() || !rows[cursor].starts_with("exposed\t") {
            return fail(format!("missing exposed row in case {name}"));
        }
        if rows[cursor].split('\t').count() != 2 {
            return fail(format!("malformed exposed row in case {name}"));
        }
        let exposed: BTreeSet<Position> =
            parse_cells(rows[cursor].split('\t').nth(1).unwrap_or(""), "exposed")?
                .into_iter()
                .collect();
        cursor += 1;
        cases.push(Case {
            name,
            seed,
            time,
            raining,
            action,
            target,
            chunks,
            loaded,
            blocks,
            exposed,
        });
    }
    if cases.is_empty() {
        return fail("fire input has no cases");
    }
    Ok(cases)
}

/// Native `fd.h` normal-cube ids (material solid and block `d()`), captured
/// from the pinned client registry.
fn is_normal_cube_id(id: u8) -> bool {
    matches!(
        id,
        1 | 2
            | 3
            | 4
            | 5
            | 7
            | 12
            | 13
            | 14
            | 15
            | 16
            | 17
            | 19
            | 21
            | 22
            | 23
            | 24
            | 25
            | 35
            | 41
            | 42
            | 43
            | 45
            | 47
            | 48
            | 49
            | 52
            | 54
            | 56
            | 57
            | 58
            | 61
            | 62
            | 73
            | 74
            | 80
            | 82
            | 84
            | 86
            | 87
            | 88
            | 89
            | 91
            | 95
    )
}

struct World {
    chunks: BTreeSet<(i32, i32)>,
    loaded: BTreeSet<(i32, i32)>,
    cells: BTreeMap<Position, (u8, u8)>,
    exposed: BTreeSet<Position>,
    raining: bool,
    time: i64,
    queue: TickQueue,
}

impl World {
    fn cell(&self, pos: Position) -> Result<(u8, u8), String> {
        if !(0..=127).contains(&pos.1) {
            return Ok((0, 0));
        }
        if !self.chunks.contains(&(pos.0 >> 4, pos.2 >> 4)) {
            return Err(format!("unsupported chunk query at {pos:?}"));
        }
        Ok(self.cells.get(&pos).copied().unwrap_or((0, 0)))
    }
    fn in_storage(&self, pos: Position) -> bool {
        (0..=127).contains(&pos.1) && self.chunks.contains(&(pos.0 >> 4, pos.2 >> 4))
    }
    fn area_loaded(&self, pos: Position) -> bool {
        if pos.1.wrapping_add(8) < 0 || pos.1.wrapping_sub(8) >= 128 {
            return false;
        }
        for cx in (pos.0.wrapping_sub(8) >> 4)..=(pos.0.wrapping_add(8) >> 4) {
            for cz in (pos.2.wrapping_sub(8) >> 4)..=(pos.2.wrapping_add(8) >> 4) {
                if !self.loaded.contains(&(cx, cz)) {
                    return false;
                }
            }
        }
        true
    }
}

impl FireWorld for World {
    type Error = String;
    fn block_id(&self, pos: Position) -> Result<u8, String> {
        Ok(self.cell(pos)?.0)
    }
    fn metadata(&self, pos: Position) -> Result<u8, String> {
        Ok(self.cell(pos)?.1)
    }
    fn set_metadata(&mut self, pos: Position, meta: u8) -> Result<bool, String> {
        if !self.in_storage(pos) {
            return Ok(false);
        }
        let cell = self.cells.entry(pos).or_insert((0, 0));
        cell.1 = meta & 15;
        Ok(true)
    }
    fn set_block(&mut self, pos: Position, id: u8) -> Result<bool, String> {
        if !self.in_storage(pos) || self.cell(pos)?.0 == id {
            return Ok(false);
        }
        if id == 0 {
            if let Some(cell) = self.cells.get_mut(&pos) {
                *cell = (0, 0);
            }
        } else {
            self.cells.insert(pos, (id, 0));
        }
        Ok(true)
    }
    fn set_block_and_metadata(&mut self, pos: Position, id: u8, meta: u8) -> Result<bool, String> {
        if !self.in_storage(pos) || self.cell(pos)? == (id, meta & 15) {
            return Ok(false);
        }
        self.cells.insert(pos, (id, meta & 15));
        Ok(true)
    }
    fn schedule(&mut self, pos: Position, id: u8, delay: i32) -> Result<(), String> {
        let context = ScheduleContext::new(
            self.time,
            self.area_loaded(pos),
            false,
            self.cell(pos).map_or(0, |cell| cell.0),
        );
        self.queue
            .schedule(pos.0, pos.1, pos.2, id, delay, context)
            .map_err(|error| error.to_string())?;
        Ok(())
    }
    fn is_air(&self, pos: Position) -> Result<bool, String> {
        Ok(self.cell(pos)?.0 == 0)
    }
    fn is_normal_cube(&self, pos: Position) -> Result<bool, String> {
        Ok(is_normal_cube_id(self.cell(pos)?.0))
    }
    fn is_raining(&self) -> Result<bool, String> {
        Ok(self.raining)
    }
    fn can_lightning_strike_at(&self, pos: Position) -> Result<bool, String> {
        Ok(self.raining && self.exposed.contains(&pos))
    }
    fn prime_tnt(&mut self, pos: Position) -> Result<(), String> {
        // Unreachable in the frozen corpus (id 46 setups are rejected); the
        // module records the event and a caller world owns the explosion.
        let _ = pos;
        Ok(())
    }
}

impl FireAnimateWorld for World {
    fn play_sound(
        &mut self,
        _x: f64,
        _y: f64,
        _z: f64,
        _name: &'static str,
        _volume: f32,
        _pitch: f32,
    ) -> Result<(), String> {
        Ok(())
    }
    fn add_particle(
        &mut self,
        _name: &'static str,
        _x: f64,
        _y: f64,
        _z: f64,
        _vx: f64,
        _vy: f64,
        _vz: f64,
    ) -> Result<(), String> {
        Ok(())
    }
}

fn bool_bit(value: bool) -> u8 {
    u8::from(value)
}

fn format_event(event: &FireEvent, out: &mut String) {
    match event {
        FireEvent::Block { position, id } => {
            out.push_str(&format!(
                "q\tblock\t{}\t{}\t{}\t{id}\n",
                position.0, position.1, position.2
            ));
        }
        FireEvent::Metadata { position, metadata } => {
            out.push_str(&format!(
                "q\tmeta\t{}\t{}\t{}\t{metadata}\n",
                position.0, position.1, position.2
            ));
        }
        FireEvent::SetMetadata {
            position,
            metadata,
            accepted,
        } => out.push_str(&format!(
            "edit\tmeta\t{}\t{}\t{}\t{metadata}\t{}\n",
            position.0,
            position.1,
            position.2,
            bool_bit(*accepted)
        )),
        FireEvent::SetBlock {
            position,
            id,
            accepted,
        } => out.push_str(&format!(
            "edit\tf\t{}\t{}\t{}\t{id}\t{}\n",
            position.0,
            position.1,
            position.2,
            bool_bit(*accepted)
        )),
        FireEvent::SetBlockAndMetadata {
            position,
            id,
            metadata,
            accepted,
        } => out.push_str(&format!(
            "edit\tb\t{}\t{}\t{}\t{id}\t{metadata}\t{}\n",
            position.0,
            position.1,
            position.2,
            bool_bit(*accepted)
        )),
        FireEvent::Schedule {
            position,
            id,
            delay,
        } => out.push_str(&format!(
            "schedule\t{}\t{}\t{}\t{id}\t{delay}\n",
            position.0, position.1, position.2
        )),
        FireEvent::IsAir { position, air } => out.push_str(&format!(
            "q\tair\t{}\t{}\t{}\t{}\n",
            position.0,
            position.1,
            position.2,
            bool_bit(*air)
        )),
        FireEvent::IsNormalCube { position, normal } => out.push_str(&format!(
            "q\tnormal\t{}\t{}\t{}\t{}\n",
            position.0,
            position.1,
            position.2,
            bool_bit(*normal)
        )),
        FireEvent::IsRaining(raining) => {
            out.push_str(&format!("q\training\t{}\n", bool_bit(*raining)));
        }
        FireEvent::CanLightningStrikeAt { position, strike } => out.push_str(&format!(
            "q\tstrike\t{}\t{}\t{}\t{}\n",
            position.0,
            position.1,
            position.2,
            bool_bit(*strike)
        )),
        FireEvent::DrawInt { bound, value } => {
            out.push_str(&format!("draw\tnextInt\t{bound}\t{value}\n"));
        }
        FireEvent::DrawFloat(value) => {
            out.push_str(&format!("draw\tnextFloat\t{:08x}\n", value.to_bits()));
        }
        FireEvent::PrimeTnt { position } => {
            out.push_str(&format!(
                "tnt\t{}\t{}\t{}\n",
                position.0, position.1, position.2
            ));
        }
        FireEvent::Sound {
            x,
            y,
            z,
            name,
            volume,
            pitch,
        } => out.push_str(&format!(
            "sound\t{name}\t{:016x}\t{:016x}\t{:016x}\t{:08x}\t{:08x}\n",
            x.to_bits(),
            y.to_bits(),
            z.to_bits(),
            volume.to_bits(),
            pitch.to_bits()
        )),
        FireEvent::Particle {
            name,
            x,
            y,
            z,
            vx,
            vy,
            vz,
        } => out.push_str(&format!(
            "particle\t{name}\t{:016x}\t{:016x}\t{:016x}\t{:016x}\t{:016x}\t{:016x}\n",
            x.to_bits(),
            y.to_bits(),
            z.to_bits(),
            vx.to_bits(),
            vy.to_bits(),
            vz.to_bits()
        )),
    }
}

fn run_case(case: &Case, out: &mut String) -> Result<(), ProbeError> {
    let mut world = World {
        chunks: case.chunks.clone(),
        loaded: case.loaded.clone(),
        cells: case.blocks.clone(),
        exposed: case.exposed.clone(),
        raining: case.raining,
        time: case.time,
        queue: TickQueue::new(),
    };
    let mut rng = JavaRandom::new(case.seed);
    let outcome = match case.action {
        Action::Tick => tick(&mut world, case.target, &mut rng).map_err(|error| {
            ProbeError(format!("fire tick failed in case {}: {error}", case.name))
        })?,
        Action::Animate => animate(&mut world, case.target, &mut rng).map_err(|error| {
            ProbeError(format!(
                "fire animate failed in case {}: {error}",
                case.name
            ))
        })?,
    };
    let draws = outcome
        .events
        .iter()
        .filter(|event| matches!(event, FireEvent::DrawInt { .. } | FireEvent::DrawFloat(_)))
        .count();
    let edits = outcome
        .events
        .iter()
        .filter(|event| {
            matches!(
                event,
                FireEvent::SetMetadata { .. }
                    | FireEvent::SetBlock { .. }
                    | FireEvent::SetBlockAndMetadata { .. }
            )
        })
        .count();
    if draws > MAX_DRAWS || edits > MAX_EDITS {
        return fail(format!("fire case {} exceeds draw/edit limits", case.name));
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
    let queue: Vec<String> = world
        .queue
        .entries()
        .map(|entry| {
            format!(
                "{}:{}:{}:{}:{}:{}",
                entry.x, entry.y, entry.z, entry.id, entry.due, entry.sequence
            )
        })
        .collect();
    if queue.is_empty() {
        out.push_str("queue\t-\n");
    } else {
        out.push_str(&format!("queue\t{}\n", queue.join(";")));
    }
    out.push_str(&format!(
        "summary\tdraws={draws}\tedits={edits}\tqueue_size={}\tqy_f={}\n",
        world.queue.pending(),
        world.queue.next_sequence()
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
        eprintln!("ticks_fire_probe: cannot read stdin: {error}");
        std::process::exit(2);
    }
    match run(&input) {
        Ok(output) => {
            use std::io::Write;
            if let Err(error) = std::io::stdout().write_all(output.as_bytes()) {
                eprintln!("ticks_fire_probe: cannot write stdout: {error}");
                std::process::exit(2);
            }
        }
        Err(error) => {
            eprintln!("ticks_fire_probe: {error}");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INPUT: &str = include_str!("../../../tests/fixtures/ticks_fire/input.tsv");

    #[test]
    fn runs_the_frozen_input_without_error() {
        let output = run(INPUT.as_bytes()).expect("frozen fire input runs");
        assert!(output.contains("schedule\t0\t64\t0\t51\t40\n"));
        assert!(output.contains("queue\t0:64:0:51:1040:0\n"));
    }

    #[test]
    fn rejects_malformed_and_late_input_without_output() {
        assert!(run(b"").is_err());
        assert!(run(b"case x\tseed=0\n").is_err());
        let without_final_lf = INPUT.strip_suffix('\n').unwrap();
        assert!(run(without_final_lf.as_bytes()).is_err());
        let with_cr = INPUT.replacen('\n', "\r\n", 20);
        assert!(run(with_cr.as_bytes()).is_err());
        let late = format!("{INPUT}block\t0\t64\t0\t51\t0\n");
        assert!(run(late.as_bytes()).is_err());
        let bad_meta = INPUT.replacen("block\t0\t64\t0\t51\t0", "block\t0\t64\t0\t51\t99", 1);
        assert!(run(bad_meta.as_bytes()).is_err());
    }
}
