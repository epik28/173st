//! Strict probe for the frozen TICKS-001-C01-Q scheduled-tick corpus.
//!
//! Reads `tests/fixtures/ticks_queue/input.tsv` from stdin and writes exactly
//! the native record rows (`event` .. `summary`) for every step, in native
//! order. The input is validated completely before any row is buffered for
//! output; a late error produces empty stdout and a diagnostic on stderr.
//!
//! The bounded world below models only what the frozen corpus exercises:
//! in-memory byte-array chunks, an explicit loaded-chunk set, sand/gravel
//! callbacks, and the synthetic callback IDs 200-203. An unmodelled callback
//! is an explicit error, never a silent no-op.

use beta_core::java_random::JavaRandom;
use beta_core::tick_queue::{
    MAX_NATIVE_PER_PASS, ScheduleContext, ScheduleOutcome, ScheduledTick, TickQueue,
};

const CHUNK_BYTES: usize = 16 * 16 * 128;
const MAX_INPUT_BYTES: usize = 8 * 1024 * 1024;
const MAX_CASES: usize = 1024;
const MAX_STEPS: usize = 65536;
const MAX_LOADED_CHUNKS: usize = 25;
const MAX_BULK: usize = 1005;

type Position = (i32, i32, i32);

#[derive(Debug)]
struct ProbeError(String);

impl std::fmt::Display for ProbeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<beta_core::tick_queue::QueueError> for ProbeError {
    fn from(error: beta_core::tick_queue::QueueError) -> Self {
        Self(error.to_string())
    }
}

fn fail<T>(message: impl Into<String>) -> Result<T, ProbeError> {
    Err(ProbeError(message.into()))
}

#[derive(Debug, Clone, Copy)]
enum Action {
    Place {
        x: i32,
        y: i32,
        z: i32,
        id: u8,
    },
    Schedule {
        x: i32,
        y: i32,
        z: i32,
        id: u8,
        delay: i32,
    },
    Unload {
        chunk_x: i32,
        chunk_z: i32,
    },
    Bulk {
        count: usize,
        x: i32,
        y: i32,
        z: i32,
        id: u8,
        delay: i32,
    },
}

#[derive(Debug)]
struct Step {
    label: String,
    time: i64,
    actions: Vec<Action>,
    pump: Option<bool>,
}

#[derive(Debug)]
struct Case {
    name: String,
    seed: i64,
    gk_fall_instantly: bool,
    remote: bool,
    loaded: Vec<(i32, i32)>,
    queue_summary: bool,
    steps: Vec<Step>,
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

fn parse_bool01(value: &str, what: &str) -> Result<bool, ProbeError> {
    match value {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => fail(format!("expected 0/1 for {what}: {value}")),
    }
}

fn parse_loaded(value: &str) -> Result<Vec<(i32, i32)>, ProbeError> {
    if value.is_empty() {
        return fail("empty loaded chunk set");
    }
    let mut chunks = Vec::new();
    for piece in value.split(';') {
        let (x, z) = piece
            .split_once(',')
            .ok_or_else(|| ProbeError("malformed loaded chunk coordinate".into()))?;
        if z.contains(',') {
            return fail("malformed loaded chunk coordinate");
        }
        chunks.push((parse_i32(x, "chunk x")?, parse_i32(z, "chunk z")?));
    }
    if chunks.len() > MAX_LOADED_CHUNKS {
        return fail("loaded chunk set exceeds 25 chunks");
    }
    let mut sorted = chunks.clone();
    sorted.sort_unstable();
    sorted.dedup();
    if sorted != chunks {
        return fail("loaded chunk set is not strictly sorted/unique");
    }
    Ok(chunks)
}

fn parse_fields<'a>(
    parts: &'a [&'a str],
    required: &[&'a str],
    optional: &[&'a str],
) -> Result<Vec<(&'a str, &'a str)>, ProbeError> {
    let mut fields = Vec::new();
    for part in parts {
        let (key, value) = part
            .split_once('=')
            .ok_or_else(|| ProbeError(format!("malformed metadata field: {part}")))?;
        if fields.iter().any(|(seen, _)| *seen == key) {
            return fail(format!("duplicate metadata field: {key}"));
        }
        if !required.contains(&key) && !optional.contains(&key) {
            return fail(format!("unknown metadata field: {key}"));
        }
        fields.push((key, value));
    }
    for key in required {
        if !fields.iter().any(|(seen, _)| *seen == *key) {
            return fail(format!("missing metadata field: {key}"));
        }
    }
    Ok(fields)
}

fn value_of<'a>(fields: &[(&'a str, &'a str)], key: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, value)| *value)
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
    if body.is_empty() {
        return fail("empty input");
    }
    let lines: Vec<&str> = body.split('\n').collect();
    let mut cases: Vec<Case> = Vec::new();
    let mut steps = 0_usize;
    let mut index = 0_usize;
    while index < lines.len() {
        let line = lines[index];
        let parts: Vec<&str> = line.split('\t').collect();
        if parts[0] != "case" || parts.len() < 2 {
            return fail(format!("expected case header at line {}", index + 1));
        }
        let name = parts[1].to_string();
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            || !name.as_bytes()[0].is_ascii_alphanumeric()
        {
            return fail("malformed case name");
        }
        if cases.iter().any(|case| case.name == name) {
            return fail("duplicate case name");
        }
        if cases.len() >= MAX_CASES {
            return fail("too many cases");
        }
        let fields = parse_fields(
            &parts[2..],
            &["seed", "gk_fall_instantly", "remote", "loaded"],
            &["queue_summary"],
        )?;
        let seed = parse_i64(value_of(&fields, "seed").unwrap(), "seed")?;
        let gk_fall_instantly = parse_bool01(
            value_of(&fields, "gk_fall_instantly").unwrap(),
            "gk_fall_instantly",
        )?;
        let remote = parse_bool01(value_of(&fields, "remote").unwrap(), "remote")?;
        let loaded = parse_loaded(value_of(&fields, "loaded").unwrap())?;
        let queue_summary = match value_of(&fields, "queue_summary") {
            Some(value) => parse_bool01(value, "queue_summary")?,
            None => false,
        };
        index += 1;
        let mut case_steps = Vec::new();
        while index < lines.len() && lines[index].starts_with("step\t") {
            let step_parts: Vec<&str> = lines[index].split('\t').collect();
            if step_parts.len() != 3 {
                return fail("malformed step header");
            }
            let label = step_parts[1].to_string();
            if label.is_empty()
                || !label.as_bytes()[0].is_ascii_alphanumeric()
                || !label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            {
                return fail("malformed step label");
            }
            if case_steps.iter().any(|step: &Step| step.label == label) {
                return fail("duplicate step label");
            }
            let time_field = step_parts[2]
                .strip_prefix("time=")
                .ok_or_else(|| ProbeError("step misses time".into()))?;
            let time = parse_i64(time_field, "step time")?;
            index += 1;
            let mut actions = Vec::new();
            let mut pump = None;
            while index < lines.len() {
                let current: Vec<&str> = lines[index].split('\t').collect();
                // `pump` terminates the actions of a step: anything that would
                // be applied after it is ambiguous and is rejected.
                if pump.is_some()
                    && matches!(
                        current[0],
                        "place" | "schedule" | "unload" | "bulk" | "pump"
                    )
                {
                    return fail("action after pump");
                }
                match current[0] {
                    "place" if current.len() == 5 => {
                        let x = parse_i32(current[1], "place x")?;
                        let y = parse_i32(current[2], "place y")?;
                        let z = parse_i32(current[3], "place z")?;
                        let id = parse_u8(current[4], "place id")?;
                        if !(0..128).contains(&y) {
                            return fail("place outside y=0..127");
                        }
                        actions.push(Action::Place { x, y, z, id });
                    }
                    "schedule" if current.len() == 6 => {
                        let x = parse_i32(current[1], "schedule x")?;
                        let y = parse_i32(current[2], "schedule y")?;
                        let z = parse_i32(current[3], "schedule z")?;
                        let id = parse_u8(current[4], "schedule id")?;
                        let delay = parse_i32(current[5], "schedule delay")?;
                        if !(-64..=191).contains(&y) {
                            return fail("schedule outside bounded y=-64..191");
                        }
                        actions.push(Action::Schedule { x, y, z, id, delay });
                    }
                    "unload" if current.len() == 3 => {
                        actions.push(Action::Unload {
                            chunk_x: parse_i32(current[1], "unload x")?,
                            chunk_z: parse_i32(current[2], "unload z")?,
                        });
                    }
                    "bulk" if current.len() == 7 => {
                        let count = parse_decimal::<usize>(current[1], "bulk count")?;
                        if !(1..=MAX_BULK).contains(&count) {
                            return fail("bulk count outside 1..=1005");
                        }
                        actions.push(Action::Bulk {
                            count,
                            x: parse_i32(current[2], "bulk x")?,
                            y: parse_i32(current[3], "bulk y")?,
                            z: parse_i32(current[4], "bulk z")?,
                            id: parse_u8(current[5], "bulk id")?,
                            delay: parse_i32(current[6], "bulk delay")?,
                        });
                    }
                    "pump" if current.len() == 2 => {
                        if pump.is_some() {
                            return fail("duplicate pump in one step");
                        }
                        pump = Some(parse_bool01(current[1], "pump")?);
                    }
                    _ => break,
                }
                index += 1;
            }
            case_steps.push(Step {
                label,
                time,
                actions,
                pump,
            });
            steps += 1;
            if steps > MAX_STEPS {
                return fail("too many steps");
            }
        }
        if case_steps.is_empty() {
            return fail("case without steps");
        }
        cases.push(Case {
            name,
            seed,
            gk_fall_instantly,
            remote,
            loaded,
            queue_summary,
            steps: case_steps,
        });
    }
    Ok(cases)
}

#[derive(Clone)]
struct World {
    chunks: std::collections::BTreeMap<(i32, i32), Box<[u8; CHUNK_BYTES]>>,
    loaded: std::collections::BTreeSet<(i32, i32)>,
    queue: TickQueue,
    rng: JavaRandom,
    time: i64,
    remote: bool,
    gk_fall_instantly: bool,
    in_pump: bool,
    current_id: u8,
    draws: i64,
    step_draw_start: i64,
    events: Vec<String>,
    changed: std::collections::BTreeMap<Position, u8>,
}

impl World {
    fn new(case: &Case) -> Self {
        let mut chunks = std::collections::BTreeMap::new();
        for &(x, z) in &case.loaded {
            chunks.insert((x, z), Box::new([0_u8; CHUNK_BYTES]));
        }
        Self {
            chunks,
            loaded: case.loaded.iter().copied().collect(),
            queue: TickQueue::new(),
            rng: JavaRandom::new(case.seed),
            time: 0,
            remote: case.remote,
            gk_fall_instantly: case.gk_fall_instantly,
            in_pump: false,
            current_id: 0,
            draws: 0,
            step_draw_start: 0,
            events: Vec::new(),
            changed: std::collections::BTreeMap::new(),
        }
    }

    fn area_loaded(&self, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32) -> bool {
        if y1 < 0 || y0 >= 128 {
            return false;
        }
        let (cx0, cx1) = (x0 >> 4, x1 >> 4);
        let (cz0, cz1) = (z0 >> 4, z1 >> 4);
        let mut cx = cx0;
        while cx <= cx1 {
            let mut cz = cz0;
            while cz <= cz1 {
                if !self.loaded.contains(&(cx, cz)) {
                    return false;
                }
                cz += 1;
            }
            cx += 1;
        }
        true
    }

    fn chunk_index(x: i32, y: i32, z: i32) -> usize {
        (((x & 15) as usize) << 11) | (((z & 15) as usize) << 7) | (y as usize)
    }

    fn block(&self, x: i32, y: i32, z: i32) -> Result<u8, ProbeError> {
        if !(0..128).contains(&y) {
            return Ok(0);
        }
        let chunk = self.chunks.get(&(x >> 4, z >> 4)).ok_or_else(|| {
            ProbeError(format!("block read outside existing chunk at {x},{y},{z}"))
        })?;
        Ok(chunk[Self::chunk_index(x, y, z)])
    }

    fn place(&mut self, x: i32, y: i32, z: i32, id: u8) -> Result<(), ProbeError> {
        if !(0..128).contains(&y) {
            return fail("place outside y=0..127");
        }
        let chunk = self
            .chunks
            .get_mut(&(x >> 4, z >> 4))
            .ok_or_else(|| ProbeError("place outside loaded chunks".into()))?;
        chunk[Self::chunk_index(x, y, z)] = id;
        Ok(())
    }

    fn schedule(&mut self, x: i32, y: i32, z: i32, id: u8, delay: i32) -> Result<(), ProbeError> {
        if self.in_pump {
            self.push_event(format!("event\tschedule\t{x}\t{y}\t{z}\t{id}\t{delay}"));
        }
        let area_loaded = self.area_loaded(
            x.wrapping_sub(8),
            y.wrapping_sub(8),
            z.wrapping_sub(8),
            x.wrapping_add(8),
            y.wrapping_add(8),
            z.wrapping_add(8),
        );
        let world_block = if area_loaded && self.remote {
            self.block(x, y, z)?
        } else {
            0
        };
        let outcome = self.queue.schedule(
            x,
            y,
            z,
            id,
            delay,
            ScheduleContext::new(self.time, area_loaded, self.remote, world_block),
        )?;
        if let ScheduleOutcome::RemoteCallback(tick) = outcome {
            self.invoke(tick)?;
        }
        Ok(())
    }

    fn push_event(&mut self, row: String) {
        self.events.push(row);
    }

    fn invoke(&mut self, tick: ScheduledTick) -> Result<(), ProbeError> {
        self.current_id = tick.id;
        let draws_before = self.draws;
        let index = self.events.len();
        let callback_event = matches!(tick.id, 12 | 13 | 200 | 201 | 202);
        if callback_event {
            self.push_event(format!(
                "event\tcallback\t{}\t{}\t{}\t{}\t0",
                tick.id, tick.x, tick.y, tick.z
            ));
        }
        match tick.id {
            12 | 13 => self.sand_callback(tick.x, tick.y, tick.z, tick.id)?,
            200 | 201 => {}
            202 => {
                self.draw_int(37);
            }
            203 => {}
            other => return fail(format!("unsupported callback id {other}")),
        }
        if callback_event {
            let draws = self.draws - draws_before;
            let row = &mut self.events[index];
            let prefix = row.rsplit_once('\t').unwrap().0;
            *row = format!("{prefix}\t{draws}");
        }
        Ok(())
    }

    fn sand_passable(&self, id: u8) -> bool {
        matches!(id, 0 | 8..=11 | 51)
    }

    fn sand_can_fall(&self, x: i32, y: i32, z: i32) -> Result<bool, ProbeError> {
        Ok(self.sand_passable(self.block(x, y, z)?))
    }

    fn sand_callback(&mut self, x: i32, y: i32, z: i32, id: u8) -> Result<(), ProbeError> {
        if !self.sand_can_fall(x, y.wrapping_sub(1), z)? || y < 0 {
            return Ok(());
        }
        let area32 = self.area_loaded(
            x.wrapping_sub(32),
            y.wrapping_sub(32),
            z.wrapping_sub(32),
            x.wrapping_add(32),
            y.wrapping_add(32),
            z.wrapping_add(32),
        );
        if !self.gk_fall_instantly && area32 {
            if self.in_pump {
                self.push_event(format!("event\tspawn\t{id}\t{}\t{}\t{}", x, y, z));
            }
            return Ok(());
        }
        self.set_block(x, y, z, 0)?;
        let mut landing = y;
        while self.sand_can_fall(x, landing.wrapping_sub(1), z)? && landing > 0 {
            landing -= 1;
        }
        if landing > 0 {
            self.set_block(x, landing, z, id)?;
        }
        Ok(())
    }

    /// `fd.f(IIII)`: write the chunk byte, run the new block's `onBlockAdded`
    /// hook and notify the six neighbours, in native order.
    fn set_block(&mut self, x: i32, y: i32, z: i32, id: u8) -> Result<bool, ProbeError> {
        let before = self.block(x, y, z)?;
        if before == id {
            return Ok(false);
        }
        if self.in_pump {
            self.push_event(format!("event\tset\t{x}\t{y}\t{z}\t{id}"));
            self.changed.insert((x, y, z), id);
        }
        if !(0..128).contains(&y) {
            return Ok(false);
        }
        let Some(chunk) = self.chunks.get_mut(&(x >> 4, z >> 4)) else {
            return Ok(false);
        };
        chunk[Self::chunk_index(x, y, z)] = id;
        if id != 0 {
            self.on_block_added(x, y, z, id)?;
        }
        self.notify_neighbors(x, y, z)?;
        Ok(true)
    }

    fn on_block_added(&mut self, x: i32, y: i32, z: i32, id: u8) -> Result<(), ProbeError> {
        if matches!(id, 12 | 13) {
            self.schedule(x, y, z, id, 3)?;
        }
        Ok(())
    }

    fn notify_neighbors(&mut self, x: i32, y: i32, z: i32) -> Result<(), ProbeError> {
        for (dx, dy, dz) in [
            (-1, 0, 0),
            (1, 0, 0),
            (0, -1, 0),
            (0, 1, 0),
            (0, 0, -1),
            (0, 0, 1),
        ] {
            let (nx, ny, nz) = (x.wrapping_add(dx), y.wrapping_add(dy), z.wrapping_add(dz));
            let neighbor = self.block(nx, ny, nz)?;
            if matches!(neighbor, 12 | 13) {
                self.schedule(nx, ny, nz, neighbor, 3)?;
            }
        }
        Ok(())
    }

    fn draw_int(&mut self, bound: i32) -> i32 {
        let value = self.rng.next_int_bound(bound).expect("positive bound");
        self.draws += 1;
        self.push_event(format!(
            "event\tdraw\t{}\tnextInt\t{}\t{}",
            self.current_id, bound, value
        ));
        value
    }

    #[allow(dead_code)]
    fn draw_float(&mut self) -> f32 {
        let value = self.rng.next_float();
        self.draws += 1;
        self.push_event(format!(
            "event\tdraw\t{}\tnextFloat\t-\t{:08x}",
            self.current_id,
            value.to_bits()
        ));
        value
    }

    fn pump(&mut self, force: bool) -> Result<bool, ProbeError> {
        self.in_pump = true;
        let limit = self.queue.pending().min(MAX_NATIVE_PER_PASS);
        for _ in 0..limit {
            let Some(tick) = self.queue.pop_due(self.time, force) else {
                break;
            };
            let area = self.area_loaded(
                tick.x.wrapping_sub(8),
                tick.y.wrapping_sub(8),
                tick.z.wrapping_sub(8),
                tick.x.wrapping_add(8),
                tick.y.wrapping_add(8),
                tick.z.wrapping_add(8),
            );
            if !area {
                continue;
            }
            let block = self.block(tick.x, tick.y, tick.z)?;
            if block != tick.id || block == 0 {
                continue;
            }
            self.invoke(tick)?;
        }
        self.in_pump = false;
        Ok(!self.queue.is_empty())
    }

    fn queue_text(&self, summary: bool) -> String {
        let rows: Vec<String> = self
            .queue
            .entries()
            .map(|tick| {
                format!(
                    "{}:{}:{}:{}:{}:{}",
                    tick.x, tick.y, tick.z, tick.id, tick.due, tick.sequence
                )
            })
            .collect();
        if summary && rows.len() > 8 {
            return format!(
                "count={}\tfirst={}\tlast={}",
                rows.len(),
                rows[0],
                rows[rows.len() - 1]
            );
        }
        rows.join(",")
    }

    fn identity_text(&self, summary: bool) -> String {
        let rows: Vec<String> = self
            .queue
            .identities()
            .map(|identity| {
                format!(
                    "{}:{}:{}:{}",
                    identity.x, identity.y, identity.z, identity.id
                )
            })
            .collect();
        if summary && rows.len() > 8 {
            return format!(
                "count={}\tfirst={}\tlast={}",
                rows.len(),
                rows[0],
                rows[rows.len() - 1]
            );
        }
        rows.join(";")
    }

    fn state_text(&self) -> String {
        self.changed
            .iter()
            .map(|((x, y, z), id)| format!("{x},{y},{z}={id}"))
            .collect::<Vec<_>>()
            .join(";")
    }
}

fn run_case(case: &Case, out: &mut String) -> Result<(), ProbeError> {
    let mut world = World::new(case);
    for step in &case.steps {
        world.time = step.time;
        world.events.clear();
        world.changed.clear();
        world.step_draw_start = world.draws;
        for action in &step.actions {
            match *action {
                Action::Place { x, y, z, id } => world.place(x, y, z, id)?,
                Action::Schedule { x, y, z, id, delay } => world.schedule(x, y, z, id, delay)?,
                Action::Unload { chunk_x, chunk_z } => {
                    world.loaded.remove(&(chunk_x, chunk_z));
                }
                Action::Bulk {
                    count,
                    x,
                    y,
                    z,
                    id,
                    delay,
                } => {
                    for i in 0..count {
                        let bx = x.wrapping_add((i & 15) as i32);
                        let bz = z.wrapping_add(((i >> 4) & 15) as i32);
                        let by = y.wrapping_add((i >> 8) as i32);
                        world.place(bx, by, bz, id)?;
                        world.schedule(bx, by, bz, id, delay)?;
                    }
                }
            }
        }
        let pump = match step.pump {
            Some(force) => {
                let remaining = world.pump(force)?;
                Some(remaining)
            }
            None => None,
        };
        for event in &world.events {
            out.push_str(event);
            out.push('\n');
        }
        out.push_str("queue\t");
        out.push_str(&world.queue_text(case.queue_summary));
        out.push('\n');
        out.push_str("identities\t");
        out.push_str(&world.identity_text(case.queue_summary));
        out.push('\n');
        out.push_str("state\t");
        out.push_str(&world.state_text());
        out.push('\n');
        out.push_str(&format!(
            "summary\tpump={}\tremaining={}\tqy_f={}\te_size={}\tf_size={}\tdraws={}\n",
            match pump {
                None => "none".to_string(),
                Some(true) => "1".to_string(),
                Some(false) => "0".to_string(),
            },
            u8::from(!world.queue.is_empty()),
            world.queue.next_sequence(),
            world.queue.pending(),
            world.queue.identities().count(),
            world.draws - world.step_draw_start
        ));
    }
    Ok(())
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
        eprintln!("ticks_queue_probe: cannot read stdin: {error}");
        std::process::exit(2);
    }
    match run(&input) {
        Ok(output) => {
            use std::io::Write;
            if let Err(error) = std::io::stdout().write_all(output.as_bytes()) {
                eprintln!("ticks_queue_probe: cannot write stdout: {error}");
                std::process::exit(2);
            }
        }
        Err(error) => {
            eprintln!("ticks_queue_probe: {error}");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INPUT: &str = include_str!("../../../tests/fixtures/ticks_queue/input.tsv");

    #[test]
    fn runs_the_frozen_input_without_error() {
        let output = run(INPUT.as_bytes()).expect("frozen input runs");
        assert!(output.contains("summary\tpump=1"));
        assert!(output.contains("0:65:0:12:3:1,0:63:0:12:3:2"));
    }

    #[test]
    fn rejects_malformed_and_late_input_without_output() {
        assert!(run(b"").is_err());
        assert!(run(b"case x\tseed=0\tgk_fall_instantly=0\tremote=0\tloaded=0,0").is_err());
        assert!(run(b"case x\tseed=0\tgk_fall_instantly=0\tremote=0\tloaded=0,0\n").is_err());
        let good = INPUT;
        let without_final_lf = good.strip_suffix('\n').unwrap();
        assert!(run(without_final_lf.as_bytes()).is_err());
        let with_cr = good.replacen('\n', "\r\n", 20);
        assert!(run(with_cr.as_bytes()).is_err());
        let late = format!("{good}place\t0\t0\t0\t1\n");
        assert!(run(late.as_bytes()).is_err());
        let bad_y = good.replacen(
            "schedule\t0\t64\t0\t201\t5",
            "schedule\t0\t192\t0\t201\t5",
            1,
        );
        assert!(run(bad_y.as_bytes()).is_err());
        let bad_step = good.replacen("step\tpump-at-due\ttime=5", "step\tpump-at-due\ttime=+5", 1);
        assert!(run(bad_step.as_bytes()).is_err());
    }
}
