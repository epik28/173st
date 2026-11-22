//! Strict stdin/stdout probe for the frozen `fluids_tick` native corpus.
//!
//! Reads one bounded case from stdin in the format emitted by
//! `tools/parity/fluids_tick_run.py::_input_bytes` and writes only the ordered
//! record rows parsed by `_expected_bytes`. Any late error aborts before a
//! single byte reaches stdout.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read, Write};

use beta_core::fluids::{
    self, Bounds, DirectTick, FluidCell, FluidEvent, FluidPos, FluidTick, FluidTickInput,
    LAVA_STILL, TickAction, TickTrigger, WATER_FLOW,
};

#[derive(Debug)]
struct ProbeError(String);

impl From<String> for ProbeError {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for ProbeError {
    fn from(value: &str) -> Self {
        Self(value.to_string())
    }
}

fn main() {
    let result = run();
    match result {
        Ok(output) => {
            let stdout = io::stdout();
            let mut handle = stdout.lock();
            if handle.write_all(output.as_bytes()).is_err() {
                std::process::exit(1);
            }
        }
        Err(error) => {
            eprintln!("fluids_tick_probe: {}", error.0);
            std::process::exit(1);
        }
    }
}

fn run() -> Result<String, ProbeError> {
    let mut raw = String::new();
    io::stdin()
        .read_to_string(&mut raw)
        .map_err(|error| ProbeError(format!("stdin: {error}")))?;
    let lines: Vec<&str> = raw.lines().collect();
    if lines.is_empty() {
        return Err("empty input".into());
    }
    parse_case(&lines)
}

fn parse_case(lines: &[&str]) -> Result<String, ProbeError> {
    let mut index = 0;
    let header = expect(lines, &mut index, "case")?;
    let fields: Vec<&str> = header.split('\t').collect();
    if fields.len() != 2 || fields[1].is_empty() {
        return Err("malformed case row".into());
    }
    let name = fields[1];

    let meta = expect(lines, &mut index, "meta")?;
    let meta_fields: Vec<&str> = meta.split('\t').collect();
    if meta_fields.len() != 6 {
        return Err("malformed meta row".into());
    }
    let id = parse_u8(meta_fields[1], "fluid id")?;
    let block_metadata = parse_u8(meta_fields[2], "metadata")?;
    if !(WATER_FLOW..=LAVA_STILL).contains(&id) || block_metadata > 15 {
        return Err("fluid id/metadata outside contract".into());
    }
    let dimension = parse_i32(meta_fields[3], "dimension")?;
    if !(-1..=0).contains(&dimension) {
        return Err("dimension outside contract".into());
    }
    let trigger = match meta_fields[4] {
        "pump" => TickTrigger::Pump,
        "actions" => TickTrigger::Actions,
        "flow-tick" => TickTrigger::FlowTick,
        "still-neighbor" => TickTrigger::StillNeighbor,
        "random-tick" => TickTrigger::RandomTick,
        other => return Err(format!("unknown trigger: {other}").into()),
    };
    let action =
        TickAction::parse(meta_fields[5]).ok_or_else(|| ProbeError("unknown action".into()))?;

    let seed_row = expect(lines, &mut index, "seed")?;
    let seed_fields: Vec<&str> = seed_row.split('\t').collect();
    if seed_fields.len() != 2 {
        return Err("malformed seed row".into());
    }
    let seed = parse_i64(seed_fields[1], "seed")?;

    let mut cells = BTreeMap::new();
    let mut min_x = i32::MAX;
    let mut max_x = i32::MIN;
    let mut min_y = i32::MAX;
    let mut max_y = i32::MIN;
    let mut min_z = i32::MAX;
    let mut max_z = i32::MIN;
    while index < lines.len() && lines[index].starts_with("cell\t") {
        let fields: Vec<&str> = lines[index].split('\t').collect();
        if fields.len() != 6 {
            return Err("malformed cell row".into());
        }
        let x = parse_i32(fields[1], "cell x")?;
        let y = parse_i32(fields[2], "cell y")?;
        let z = parse_i32(fields[3], "cell z")?;
        let cid = parse_u8(fields[4], "cell id")?;
        let cmeta = parse_u8(fields[5], "cell metadata")?;
        cells.insert(
            (x, y, z),
            FluidCell::Loaded(fluids::FluidBlock {
                id: cid,
                metadata: cmeta,
            }),
        );
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
        min_z = min_z.min(z);
        max_z = max_z.max(z);
        index += 1;
    }
    if cells.len() != 100 {
        return Err(format!("expected 100 cells, got {}", cells.len()).into());
    }
    let bounds = Bounds {
        min_x,
        max_x,
        min_y,
        max_y,
        min_z,
        max_z,
    };

    // Scene provenance: all frozen cases use a 3x3 preload radius except the
    // three boundary scenes that deliberately expose a single loaded chunk.
    // With radius 1 every snapshot column is already loaded, so no load
    // requests are observed; with radius 0 only non-air columns are loaded.
    let single_chunk = matches!(
        name,
        "boundary-one-unloaded-neighbor"
            | "boundary-flow-into-unloaded"
            | "boundary-chunk-load-notification"
    );
    let mut loaded_chunks: BTreeSet<(i32, i32)> = BTreeSet::new();
    for (position, cell) in &cells {
        if let FluidCell::Loaded(block) = cell
            && block.id != 0
        {
            let chunk = (position.0 >> 4, position.2 >> 4);
            if single_chunk {
                loaded_chunks.insert(chunk);
            } else {
                for dz in -1..=1 {
                    for dx in -1..=1 {
                        loaded_chunks.insert((chunk.0 + dx, chunk.1 + dz));
                    }
                }
            }
        }
    }

    let mut queue = Vec::new();
    while index < lines.len() && lines[index].starts_with("queue\t") {
        let fields: Vec<&str> = lines[index].split('\t').collect();
        if fields.len() != 6 {
            return Err("malformed queue row".into());
        }
        let x = parse_i32(fields[1], "queue x")?;
        let y = parse_i32(fields[2], "queue y")?;
        let z = parse_i32(fields[3], "queue z")?;
        let qid = parse_u8(fields[4], "queue id")?;
        let due = parse_i64(fields[5], "queue due")?;
        queue.push(FluidTick {
            position: (x, y, z),
            id: qid,
            due_time: due,
        });
        index += 1;
    }

    let run_row = expect(lines, &mut index, "run")?;
    let run_fields: Vec<&str> = run_row.split('\t').collect();
    if run_fields.len() != 2 {
        return Err("malformed run row".into());
    }
    let world_time = parse_i64(run_fields[1], "world time")?;

    let direct = if index < lines.len() && lines[index].starts_with("direct\t") {
        let fields: Vec<&str> = lines[index].split('\t').collect();
        if fields.len() != 6 {
            return Err("malformed direct row".into());
        }
        let direct_trigger = match fields[1] {
            "flow-tick" => TickTrigger::FlowTick,
            "still-neighbor" => TickTrigger::StillNeighbor,
            "random-tick" => TickTrigger::RandomTick,
            other => return Err(format!("unknown direct trigger: {other}").into()),
        };
        let x = parse_i32(fields[2], "direct x")?;
        let y = parse_i32(fields[3], "direct y")?;
        let z = parse_i32(fields[4], "direct z")?;
        let did = parse_u8(fields[5], "direct id")?;
        index += 1;
        Some(DirectTick {
            trigger: direct_trigger,
            position: (x, y, z),
            id: did,
        })
    } else {
        None
    };
    if index != lines.len() {
        return Err("unexpected trailing input".into());
    }

    let input = FluidTickInput {
        world_time,
        cells,
        queue,
        trigger,
        action,
        direct,
        dimension,
        seed,
        loaded_chunks,
        snapshot: bounds,
        max_ticks: fluids::MAX_FLUID_TICKS,
    };
    let result = fluids::transition_fluid_ticks(input)
        .map_err(|error| ProbeError(format!("transition: {error}")))?;
    let _ = name;
    Ok(format_output(&result))
}

fn format_output(result: &fluids::FluidTickResult) -> String {
    let mut out = String::new();
    out.push_str(&format!("result\tpending={}\n", u8::from(result.pending)));
    for event in &result.events {
        match event {
            FluidEvent::Edit {
                position,
                before,
                after,
            } => out.push_str(&format!(
                "edit\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                position.0,
                position.1,
                position.2,
                before.id,
                before.metadata,
                after.id,
                after.metadata
            )),
            FluidEvent::Schedule {
                position,
                id,
                delay,
            } => out.push_str(&format!(
                "schedule\t{}\t{}\t{}\t{}\t{}\n",
                position.0, position.1, position.2, id, delay
            )),
            FluidEvent::Neighbor { position, id } => out.push_str(&format!(
                "neighbor\t{}\t{}\t{}\t{}\n",
                position.0, position.1, position.2, id
            )),
            FluidEvent::Light { position } => out.push_str(&format!(
                "light\t{}\t{}\t{}\n",
                position.0, position.1, position.2
            )),
            FluidEvent::LightUpdate { position, a, b, c } => out.push_str(&format!(
                "lightupdate\t{}\t{}\t{}\t{}\t{}\t{}\n",
                position.0, position.1, position.2, a, b, c
            )),
            FluidEvent::Load { chunk_x, chunk_z } => {
                out.push_str(&format!("load\t{chunk_x}\t{chunk_z}\n"));
            }
        }
    }
    let queue = result
        .queue_after
        .iter()
        .map(|tick| {
            format!(
                "{}:{}:{}:{}:{}",
                tick.position.0, tick.position.1, tick.position.2, tick.id, tick.due_time
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    out.push_str(&format!("queue_after\t{queue}\n"));
    // Native snapshot order: y descending, then z ascending, then x ascending.
    // Bounds are recovered from the output cells themselves.
    let mut xs = BTreeSet::new();
    let mut ys = BTreeSet::new();
    let mut zs = BTreeSet::new();
    for position in result.cells.keys() {
        xs.insert(position.0);
        ys.insert(position.1);
        zs.insert(position.2);
    }
    for y in ys.into_iter().rev() {
        for z in &zs {
            for x in &xs {
                if let Some(FluidCell::Loaded(block)) = result.cells.get(&(*x, y, *z)) {
                    out.push_str(&format!(
                        "state\t{}\t{}\t{}\t{}\t{}\n",
                        x, y, z, block.id, block.metadata
                    ));
                }
            }
        }
    }
    let draws = result
        .rng_draws
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(";");
    out.push_str(&format!("rng\t{}\t{draws}\n", result.rng_draws.len()));
    out
}

fn expect<'a>(lines: &[&'a str], index: &mut usize, prefix: &str) -> Result<&'a str, ProbeError> {
    let line = *lines
        .get(*index)
        .ok_or_else(|| ProbeError(format!("missing {prefix} row")))?;
    if !line.starts_with(prefix) {
        return Err(format!("expected {prefix} row, got {line}").into());
    }
    *index += 1;
    Ok(line)
}

fn parse_i32(value: &str, label: &str) -> Result<i32, ProbeError> {
    if value.is_empty() || (value.starts_with('-') && value.len() == 1) {
        return Err(format!("invalid {label}: {value}").into());
    }
    let digits = value.strip_prefix('-').unwrap_or(value);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!("invalid {label}: {value}").into());
    }
    value
        .parse::<i32>()
        .map_err(|_| format!("invalid {label}: {value}").into())
}

fn parse_i64(value: &str, label: &str) -> Result<i64, ProbeError> {
    if value.is_empty() || (value.starts_with('-') && value.len() == 1) {
        return Err(format!("invalid {label}: {value}").into());
    }
    let digits = value.strip_prefix('-').unwrap_or(value);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!("invalid {label}: {value}").into());
    }
    value
        .parse::<i64>()
        .map_err(|_| format!("invalid {label}: {value}").into())
}

fn parse_u8(value: &str, label: &str) -> Result<u8, ProbeError> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!("invalid {label}: {value}").into());
    }
    value
        .parse::<u8>()
        .map_err(|_| format!("invalid {label}: {value}").into())
}

// Keep the import used even if the parser changes later.
#[allow(dead_code)]
fn _position(_: FluidPos) {}
