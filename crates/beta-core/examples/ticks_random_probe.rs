//! Strict probe for the frozen TICKS-001-C01-R random-tick corpus.
//!
//! Reads `tests/fixtures/ticks_random/input.tsv` from stdin and writes exactly
//! the native record rows (`selection` .. `state`) for every case, in native
//! order. Input is validated completely first; any error (including a late
//! one) leaves stdout empty and reports on stderr with exit code 2.
//!
//! The bounded world models the frozen corpus: one active chunk of in-memory
//! bytes, synthetic IDs 200/201 (plus 202/203 for the shared registry), the
//! native 32-ID random-tickable table, and the recorder behaviour that the C01
//! oracle observed. Real block callbacks are not executed here; selecting one
//! is an explicit error instead of a silent no-op.

use beta_core::java_random::JavaRandom;
use beta_core::random_block_runtime::is_native_random_tickable;
use beta_core::random_tick::{
    ChunkState, Draw, DrawScope, LightKind, Player, RandomTickState, RandomTickWorld, Selection,
    TickOutcome,
};
use sha2::{Digest, Sha256};

const CHUNK_BYTES: usize = 16 * 16 * 128;
const MAX_INPUT_BYTES: usize = 8 * 1024 * 1024;
const MAX_CASES: usize = 1024;

#[derive(Debug)]
struct ProbeError(String);

impl std::fmt::Display for ProbeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

fn fail<T>(message: impl Into<String>) -> Result<T, ProbeError> {
    Err(ProbeError(message.into()))
}

#[derive(Debug)]
struct Case {
    name: String,
    cx: i32,
    cz: i32,
    g0: i32,
    seed: i64,
    q: i32,
    players: Vec<(i32, i32, i32)>,
    height: i32,
    rain: bool,
    thunder: bool,
    lightning: bool,
    biome_snow: bool,
    cave_light: u8,
    pattern: Vec<u8>,
    layers: Vec<(i32, u8)>,
    blocks: Vec<(i32, i32, i32, u8)>,
}

fn parse_decimal<T: std::str::FromStr>(value: &str, what: &str) -> Result<T, ProbeError> {
    let (negative, digits) = match value.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, value),
    };
    let canonical = !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && (digits.len() == 1 || !digits.starts_with('0'))
        && !(negative && digits == "0");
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

fn parse_bool01(value: &str, what: &str) -> Result<bool, ProbeError> {
    match value {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => fail(format!("expected 0/1 for {what}: {value}")),
    }
}

fn parse_case(parts: &[&str], seen: &[String]) -> Result<Case, ProbeError> {
    let name = parts[1].to_string();
    if name.is_empty()
        || !name.as_bytes()[0].is_ascii_alphanumeric()
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return fail("malformed case name");
    }
    if seen.contains(&name) {
        return fail("duplicate case name");
    }
    let required = [
        "chunk",
        "g0",
        "seed",
        "q",
        "time",
        "players",
        "height",
        "rain",
        "thunder",
        "lightning",
        "biome_snow",
        "cave_light",
    ];
    let mut fields: Vec<(&str, &str)> = Vec::new();
    for part in &parts[2..] {
        let (key, value) = part
            .split_once('=')
            .ok_or_else(|| ProbeError(format!("malformed metadata field: {part}")))?;
        if fields.iter().any(|(seen, _)| *seen == key) {
            return fail(format!("duplicate metadata field: {key}"));
        }
        if !required.contains(&key) {
            return fail(format!("unknown metadata field: {key}"));
        }
        fields.push((key, value));
    }
    let value = |key: &str| -> Result<&str, ProbeError> {
        fields
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, value)| *value)
            .ok_or_else(|| ProbeError(format!("missing metadata field: {key}")))
    };
    let chunk = value("chunk")?;
    let (cx, cz) = chunk
        .split_once(',')
        .ok_or_else(|| ProbeError("malformed active chunk".into()))?;
    if cz.contains(',') {
        return fail("malformed active chunk");
    }
    let players_text = value("players")?;
    let mut players = Vec::new();
    if !players_text.is_empty() {
        for piece in players_text.split(';') {
            let coords: Vec<&str> = piece.split(',').collect();
            if coords.len() != 3 {
                return fail("malformed player coordinate");
            }
            players.push((
                parse_i32(coords[0], "player x")?,
                parse_i32(coords[1], "player y")?,
                parse_i32(coords[2], "player z")?,
            ));
        }
    }
    let cave_light = parse_u8(value("cave_light")?, "cave light")?;
    parse_i64(value("time")?, "time")?;
    Ok(Case {
        name,
        cx: parse_i32(cx, "chunk x")?,
        cz: parse_i32(cz, "chunk z")?,
        g0: parse_i32(value("g0")?, "g0")?,
        seed: parse_i64(value("seed")?, "seed")?,
        q: parse_i32(value("q")?, "q")?,
        players,
        height: parse_i32(value("height")?, "height")?,
        rain: parse_bool01(value("rain")?, "rain")?,
        thunder: parse_bool01(value("thunder")?, "thunder")?,
        lightning: parse_bool01(value("lightning")?, "lightning")?,
        biome_snow: parse_bool01(value("biome_snow")?, "biome_snow")?,
        cave_light,
        pattern: Vec::new(),
        layers: Vec::new(),
        blocks: Vec::new(),
    })
}

fn parse_input(bytes: &[u8]) -> Result<Vec<Case>, ProbeError> {
    if bytes.len() > MAX_INPUT_BYTES {
        return fail("input exceeds 8 MiB");
    }
    if !bytes.is_ascii() {
        return fail("input is not ASCII");
    }
    let text = std::str::from_utf8(bytes).map_err(|_| ProbeError("input is not UTF-8".into()))?;
    if !text.ends_with('\n') {
        return fail("input must end with LF");
    }
    if text.contains('\r') {
        return fail("input contains CR");
    }
    let body = &text[..text.len() - 1];
    let lines: Vec<&str> = body.split('\n').collect();
    let mut cases: Vec<Case> = Vec::new();
    let mut index = 0_usize;
    while index < lines.len() {
        let parts: Vec<&str> = lines[index].split('\t').collect();
        if parts[0] != "case" || parts.len() < 2 {
            return fail(format!("expected case header at line {}", index + 1));
        }
        if cases.len() >= MAX_CASES {
            return fail("too many cases");
        }
        let names: Vec<String> = cases.iter().map(|case| case.name.clone()).collect();
        let mut case = parse_case(&parts, &names)?;
        index += 1;
        if index >= lines.len() || !lines[index].starts_with("pattern\t") {
            return fail("pattern row missing");
        }
        let pattern_parts: Vec<&str> = lines[index].split('\t').collect();
        if pattern_parts.len() != 2 {
            return fail("malformed pattern");
        }
        for piece in pattern_parts[1].split(',') {
            case.pattern.push(parse_u8(piece, "pattern id")?);
        }
        if case.pattern.is_empty() {
            return fail("empty pattern");
        }
        index += 1;
        while index < lines.len() && lines[index].starts_with("layer\t") {
            let fields: Vec<&str> = lines[index].split('\t').collect();
            if fields.len() != 3 {
                return fail("malformed layer");
            }
            let y = parse_i32(fields[1], "layer y")?;
            if !(0..128).contains(&y) {
                return fail("layer outside y=0..127");
            }
            case.layers.push((y, parse_u8(fields[2], "layer id")?));
            index += 1;
        }
        while index < lines.len() && lines[index].starts_with("block\t") {
            let fields: Vec<&str> = lines[index].split('\t').collect();
            if fields.len() != 5 {
                return fail("malformed block");
            }
            let (x, y, z) = (
                parse_i32(fields[1], "block x")?,
                parse_i32(fields[2], "block y")?,
                parse_i32(fields[3], "block z")?,
            );
            let id = parse_u8(fields[4], "block id")?;
            if x >> 4 != case.cx || z >> 4 != case.cz || !(0..128).contains(&y) {
                return fail("block outside active chunk");
            }
            case.blocks.push((x, y, z, id));
            index += 1;
        }
        cases.push(case);
    }
    if cases.is_empty() {
        return fail("empty input");
    }
    Ok(cases)
}

struct CallbackSpan {
    selection: usize,
    before: usize,
    after: usize,
}

struct World {
    cx: i32,
    cz: i32,
    chunk: Box<[u8; CHUNK_BYTES]>,
    players: Vec<[f64; 3]>,
    height: i32,
    rain: bool,
    thunder: bool,
    lightning: bool,
    biome_snow: bool,
    cave_light: u8,
    lcg: i32,
    callback_draws: Vec<(usize, i32)>,
    callback_spans: Vec<CallbackSpan>,
    edits: Vec<String>,
    queries: std::cell::RefCell<Vec<String>>,
    spawns: Vec<String>,
    mutation_armed: bool,
    mutation_target: Option<(i32, i32, i32)>,
}

impl World {
    fn new(case: &Case) -> Self {
        let mut chunk = Box::new([0_u8; CHUNK_BYTES]);
        for index in 0..CHUNK_BYTES {
            let lx = index >> 11;
            let lz = (index >> 7) & 15;
            let ly = index & 127;
            chunk[index] = case.pattern[(lx + ly + lz) % case.pattern.len()];
        }
        for &(y, id) in &case.layers {
            for x in 0..16 {
                for z in 0..16 {
                    chunk[(x << 11) | (z << 7) | y as usize] = id;
                }
            }
        }
        for &(x, y, z, id) in &case.blocks {
            chunk[((x & 15) as usize) << 11 | (((z & 15) as usize) << 7) | y as usize] = id;
        }
        Self {
            cx: case.cx,
            cz: case.cz,
            chunk,
            players: case
                .players
                .iter()
                .map(|&(x, y, z)| [f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5])
                .collect(),
            height: case.height,
            rain: case.rain,
            thunder: case.thunder,
            lightning: case.lightning,
            biome_snow: case.biome_snow,
            cave_light: case.cave_light,
            lcg: case.g0,
            callback_draws: Vec::new(),
            callback_spans: Vec::new(),
            edits: Vec::new(),
            queries: std::cell::RefCell::new(Vec::new()),
            spawns: Vec::new(),
            mutation_armed: false,
            mutation_target: None,
        }
    }

    fn index(&self, x: i32, y: i32, z: i32) -> Option<usize> {
        if x >> 4 != self.cx || z >> 4 != self.cz || !(0..128).contains(&y) {
            return None;
        }
        Some((((x & 15) as usize) << 11) | (((z & 15) as usize) << 7) | y as usize)
    }

    fn hash(&self) -> String {
        Sha256::digest(self.chunk.as_slice())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }
}

impl RandomTickWorld for World {
    type Error = ProbeError;

    fn chunk_state(&self, cx: i32, cz: i32) -> ChunkState {
        if (cx, cz) == (self.cx, self.cz) {
            ChunkState::Loaded
        } else {
            ChunkState::Unloaded
        }
    }

    fn block(&self, x: i32, y: i32, z: i32) -> Result<u8, Self::Error> {
        match self.index(x, y, z) {
            Some(index) => Ok(self.chunk[index]),
            None => fail(format!(
                "block read outside the active chunk at {x},{y},{z}"
            )),
        }
    }

    fn metadata(&self, x: i32, y: i32, z: i32) -> Result<u8, Self::Error> {
        self.index(x, y, z)
            .map(|_| 0)
            .ok_or_else(|| ProbeError("metadata read outside the active chunk".into()))
    }

    fn saved_light(&self, x: i32, y: i32, z: i32) -> Result<u8, Self::Error> {
        self.queries.borrow_mut().push(format!(
            "query\tcave-saved\t{x}\t{y}\t{z}\t{}\tg={}",
            self.cave_light, self.lcg
        ));
        Ok(self.cave_light)
    }

    fn light_value(&self, _: LightKind, x: i32, y: i32, z: i32) -> Result<u8, Self::Error> {
        self.queries.borrow_mut().push(format!(
            "query\tcave-light\t{x}\t{y}\t{z}\t0\tg={}",
            self.lcg
        ));
        Ok(0)
    }

    fn chunk_light(&self, _: LightKind, _: i32, _: i32, _: i32) -> Result<u8, Self::Error> {
        Ok(0)
    }

    fn height(&self, x: i32, z: i32) -> Result<i32, Self::Error> {
        self.queries.borrow_mut().push(format!(
            "query\theight\t{x}\t{z}\t{}\tg={}",
            self.height, self.lcg
        ));
        Ok(self.height)
    }

    fn biome_can_snow(&self, x: i32, z: i32) -> Result<bool, Self::Error> {
        self.queries.borrow_mut().push(format!(
            "query\tbiome\t{x}\t{z}\t{}\tg={}",
            u8::from(self.biome_snow),
            self.lcg
        ));
        Ok(self.biome_snow)
    }

    fn is_raining(&self) -> bool {
        self.rain
    }

    fn is_thundering(&self) -> bool {
        self.thunder
    }

    fn can_lightning_strike_at(&self, x: i32, y: i32, z: i32) -> Result<bool, Self::Error> {
        self.queries.borrow_mut().push(format!(
            "query\tlightning\t{x}\t{y}\t{z}\t{}\tg={}",
            u8::from(self.lightning),
            self.lcg
        ));
        Ok(self.lightning)
    }

    fn nearest_player(
        &self,
        x: f64,
        y: f64,
        z: f64,
        radius: f64,
    ) -> Result<Option<Player>, Self::Error> {
        let mut best = -1.0_f64;
        let mut found = None;
        for position in &self.players {
            let dx = position[0] - x;
            let dy = position[1] - y;
            let dz = position[2] - z;
            let distance = dx * dx + dy * dy + dz * dz;
            if (radius < 0.0 || distance < radius * radius) && (best == -1.0 || distance < best) {
                best = distance;
                found = Some(*position);
            }
        }
        self.queries.borrow_mut().push(format!(
            "query\tplayer\t{}\t{}\t{}\t{}\tg={}",
            x as i32,
            y as i32,
            z as i32,
            if found.is_some() { "hit" } else { "none" },
            self.lcg
        ));
        Ok(found.map(|position| Player { position }))
    }

    fn play_sound(
        &mut self,
        _: f64,
        _: f64,
        _: f64,
        sound: &str,
        volume: f32,
        pitch: f32,
    ) -> Result<(), Self::Error> {
        self.queries.borrow_mut().push(format!(
            "query\tsound\t{sound}\t{:08x}\t{:08x}\tg={}",
            volume.to_bits(),
            pitch.to_bits(),
            self.lcg
        ));
        Ok(())
    }

    fn snow_can_place_at(&self, x: i32, y: i32, z: i32) -> Result<bool, Self::Error> {
        Ok(self.block(x, y, z)? == 0)
    }

    fn is_solid_block(&self, id: u8) -> bool {
        // The frozen oracle routes every present id through a recorder whose
        // material is solid (`ln.n`), so any non-air id is solid in this scene.
        id != 0
    }

    fn set_block(&mut self, x: i32, y: i32, z: i32, id: u8) -> Result<(), Self::Error> {
        let Some(index) = self.index(x, y, z) else {
            return Ok(());
        };
        let before = self.chunk[index];
        self.chunk[index] = id;
        self.edits
            .push(format!("edit\t{x}\t{y}\t{z}\t{before}\t{id}"));
        Ok(())
    }

    fn spawn_lightning(&mut self, x: i32, y: i32, z: i32) -> Result<(), Self::Error> {
        self.spawns.push(format!("spawn\tlightning\t{x}\t{y}\t{z}"));
        Ok(())
    }

    fn is_random_tickable(&self, id: u8) -> bool {
        match id {
            200 | 202 => true,
            201 | 203 => false,
            other => is_native_random_tickable(other),
        }
    }

    fn has_random_tick_callback(&self, id: u8) -> bool {
        self.is_random_tickable(id)
    }

    fn dispatch_random_tick(
        &mut self,
        id: u8,
        _: i32,
        _: i32,
        _: i32,
        selection: usize,
        rng: &mut JavaRandom,
    ) -> Result<(), Self::Error> {
        let before = self.callback_draws.len();
        match id {
            200 | 202 => {
                let value = rng.next_int_bound(37).expect("positive bound");
                self.callback_draws.push((selection, value));
            }
            201 | 203 => {}
            other => return fail(format!("unsupported native random callback id {other}")),
        }
        if self.mutation_armed
            && selection == 0
            && let Some((x, y, z)) = self.mutation_target
            && let Some(index) = self.index(x, y, z)
        {
            let previous = self.chunk[index];
            self.chunk[index] = 0;
            self.edits
                .push(format!("edit\t{x}\t{y}\t{z}\t{previous}\t0"));
        }
        let after = self.callback_draws.len();
        self.callback_spans.push(CallbackSpan {
            selection,
            before,
            after,
        });
        Ok(())
    }

    fn observe_lcg(&mut self, lcg: i32) {
        self.lcg = lcg;
    }
}

fn run_case(case: &Case, out: &mut String) -> Result<(), ProbeError> {
    let mut world = World::new(case);
    let mut state = RandomTickState::new(case.g0, case.q, JavaRandom::new(case.seed));
    if case.name == "callback-mutates-later" {
        let mut prep_world = World::new(case);
        let mut prep_state = RandomTickState::new(case.g0, case.q, JavaRandom::new(case.seed));
        let prepass = prep_state
            .tick_chunk(&mut prep_world, case.cx, case.cz)
            .map_err(|error| ProbeError(error.to_string()))?;
        let target = prepass
            .selections
            .iter()
            .skip(1)
            .find(|selection| selection.id == 200)
            .map(|selection| (selection.x, selection.y, selection.z))
            .ok_or_else(|| ProbeError("no later selection to mutate".into()))?;
        world.mutation_armed = true;
        world.mutation_target = Some(target);
    }
    let outcome: TickOutcome = state
        .tick_chunk(&mut world, case.cx, case.cz)
        .map_err(|error| ProbeError(error.to_string()))?;

    for selection in &outcome.selections {
        let Selection {
            index,
            g_before,
            g_after,
            x,
            y,
            z,
            id,
            tickable,
            callback,
        } = *selection;
        out.push_str(&format!(
            "selection\t{index}\t{g_before}\t{g_after}\t{x}\t{y}\t{z}\t{id}\t{}\t{}\n",
            u8::from(tickable),
            u8::from(callback)
        ));
    }
    for draw in &outcome.draws {
        match *draw {
            Draw::NextInt {
                scope,
                bound,
                value,
            } => out.push_str(&format!(
                "draw\t{}\tnextInt\t{bound}\t{value}\n",
                scope_name(scope)
            )),
            Draw::NextFloat { scope, bits } => out.push_str(&format!(
                "draw\t{}\tnextFloat\t-\t{bits:08x}\n",
                scope_name(scope)
            )),
        }
    }
    for &(selection, value) in &world.callback_draws {
        out.push_str(&format!(
            "draw\tcallback:{selection}\tnextInt\t37\t{value}\n"
        ));
    }
    let weather_draws = outcome.draws.len();
    for span in &world.callback_spans {
        let selection = &outcome.selections[span.selection];
        if !selection.callback {
            continue;
        }
        out.push_str(&format!(
            "callback\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            span.selection,
            selection.id,
            selection.x,
            selection.y,
            selection.z,
            weather_draws + span.before,
            weather_draws + span.after
        ));
    }
    for edit in &world.edits {
        out.push_str(edit);
        out.push('\n');
    }
    for query in world.queries.borrow().iter() {
        out.push_str(query);
        out.push('\n');
    }
    for spawn in &world.spawns {
        out.push_str(spawn);
        out.push('\n');
    }
    out.push_str(&format!(
        "state\tg={}\tq={}\tdraws={}\tchunk_sha256={}\n",
        state.lcg,
        state.cave_cooldown,
        weather_draws + world.callback_draws.len(),
        world.hash()
    ));
    Ok(())
}

fn scope_name(scope: DrawScope) -> &'static str {
    match scope {
        DrawScope::Cave => "cave",
        DrawScope::Lightning => "lightning",
        DrawScope::Rain => "rain",
    }
}

fn run(bytes: &[u8]) -> Result<String, ProbeError> {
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
        eprintln!("ticks_random_probe: cannot read stdin: {error}");
        std::process::exit(2);
    }
    match run(&input) {
        Ok(output) => {
            use std::io::Write;
            if let Err(error) = std::io::stdout().write_all(output.as_bytes()) {
                eprintln!("ticks_random_probe: cannot write stdout: {error}");
                std::process::exit(2);
            }
        }
        Err(error) => {
            eprintln!("ticks_random_probe: {error}");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INPUT: &str = include_str!("../../../tests/fixtures/ticks_random/input.tsv");

    #[test]
    fn runs_the_frozen_input_without_error() {
        let output = run(INPUT.as_bytes()).expect("frozen input runs");
        assert!(output.contains("callback\t0\t200\t2\t27\t13\t2\t3"));
        assert!(output.contains("edit\t13\t110\t4\t200\t0"));
        assert!(output.contains("spawn\tlightning\t1\t64\t15"));
    }

    #[test]
    fn rejects_malformed_and_late_input_without_output() {
        assert!(run(b"").is_err());
        let without_final_lf = INPUT.strip_suffix('\n').unwrap();
        assert!(run(without_final_lf.as_bytes()).is_err());
        let with_cr = INPUT.replacen('\n', "\r\n", 1);
        assert!(run(with_cr.as_bytes()).is_err());
        let late = format!("{INPUT}pattern\t0\n");
        assert!(run(late.as_bytes()).is_err());
        let bad = INPUT.replacen("g0=0", "g0=+0", 1);
        assert!(run(bad.as_bytes()).is_err());
        let bad = INPUT.replacen(
            "pattern\t0\ncase\tall-tickable",
            "pattern\t256\ncase\tall-tickable",
            1,
        );
        assert!(run(bad.as_bytes()).is_err());
    }
}
