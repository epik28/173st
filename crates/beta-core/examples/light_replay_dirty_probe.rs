//! Dirty-chunk completeness probe for the recorded 2026-11-11 replay.
//!
//! Reads one case slice of the pinned native capture, rebuilds the Rust scene
//! from the native pre-edit state, applies the single edit and relights it,
//! then prints the chunks `relight` marks dirty. A companion checker derives
//! the expected set independently from native before/after light deltas and
//! the block-face neighbour rule. No GPU, camera or user save is involved.

use beta_core::{
    block::{BlockScene, BlockSceneBounds, BlockSceneChunk, MAX_RELIGHT_CELLS},
    chunk::{BlockData, ChunkData},
    light::{emission_level, opacity_level},
};
use std::{
    collections::BTreeMap,
    io::{self, Read},
    process::ExitCode,
};

type Position = (i32, i32, i32);
type Snapshot = BTreeMap<Position, BlockData>;

struct Edit {
    position: Position,
    id: u8,
    metadata: u8,
}

#[derive(Default)]
struct Case {
    domain_seen: bool,
    default_sky_y0: u8,
    before: Snapshot,
    edit: Option<Edit>,
}

fn position(fields: &[&str]) -> Result<Position, Box<dyn std::error::Error>> {
    let point = (fields[0].parse()?, fields[1].parse()?, fields[2].parse()?);
    if !(-16..32).contains(&point.0)
        || !(0..128).contains(&point.1)
        || !(-16..32).contains(&point.2)
    {
        return Err("position outside the native nine-chunk domain".into());
    }
    Ok(point)
}

fn parse(text: &str) -> Result<Case, Box<dyn std::error::Error>> {
    let mut case = Case::default();
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let row: Vec<_> = line.split('\t').collect();
        match row.first().copied() {
            Some("case") => {}
            Some("domain") if row.len() >= 3 => {
                let fields: BTreeMap<_, _> = row[2..]
                    .iter()
                    .map(|field| field.split_once('=').ok_or("invalid domain field"))
                    .collect::<Result<_, _>>()?;
                case.default_sky_y0 = match fields.get("default_sky").copied() {
                    Some("0@y0;15@y1..127(native-lm.c-all-air)") => 0,
                    _ => return Err("unsupported default skylight".into()),
                };
                case.domain_seen = true;
            }
            Some("snapshot") => {}
            Some("state") if row.len() == 10 && row[2] == "before" => {
                let value = BlockData {
                    id: row[6].parse()?,
                    metadata: row[7].parse()?,
                    block_light: row[8].parse()?,
                    sky_light: row[9].parse()?,
                };
                if case.before.insert(position(&row[3..6])?, value).is_some() {
                    return Err("duplicate pre-edit state coordinate".into());
                }
            }
            Some("edit") if row.len() == 9 => {
                case.edit = Some(Edit {
                    position: position(&row[4..7])?,
                    id: row[7].parse()?,
                    metadata: row[8].parse()?,
                });
            }
            // Sample/height/delta evidence is pinned by independent audits.
            Some("state" | "sample" | "seed" | "height" | "delta" | "hdelta") => {}
            _ => return Err("unknown row in case slice".into()),
        }
    }
    if !case.domain_seen {
        return Err("missing domain".into());
    }
    if case.edit.is_none() {
        return Err("missing edit".into());
    }
    Ok(case)
}

fn expected(snapshot: &Snapshot, point: Position, default_sky_y0: u8) -> BlockData {
    snapshot.get(&point).copied().unwrap_or(BlockData {
        sky_light: if point.1 == 0 { default_sky_y0 } else { 15 },
        ..BlockData::default()
    })
}

fn run() -> Result<bool, Box<dyn std::error::Error>> {
    let mut input = String::new();
    io::stdin()
        .take(128 * 1024 * 1024 + 1)
        .read_to_string(&mut input)?;
    if input.len() > 128 * 1024 * 1024 {
        return Err("case slice exceeds 128 MiB".into());
    }
    let case = parse(&input)?;
    let edit = case.edit.as_ref().ok_or("missing edit")?;
    let mut chunks = Vec::new();
    for cx in -1..=1 {
        for cz in -1..=1 {
            let mut data = ChunkData::new();
            for lx in 0..16 {
                for lz in 0..16 {
                    for y in 0..128 {
                        let point = (
                            cx * 16 + i32::from(lx),
                            i32::from(y),
                            cz * 16 + i32::from(lz),
                        );
                        let mut value = expected(&case.before, point, case.default_sky_y0);
                        if point == edit.position {
                            value.id = edit.id;
                            value.metadata = edit.metadata;
                        }
                        data.set(lx, y, lz, value)?;
                    }
                }
            }
            chunks.push(BlockSceneChunk { x: cx, z: cz, data });
        }
    }
    let mut scene = BlockScene::new(BlockSceneBounds::new(-1, -1, 3, 3)?, chunks)?;
    let result = scene.relight(edit.position, MAX_RELIGHT_CELLS, |id, _| {
        (opacity_level(id), emission_level(id))
    })?;
    let dirty = result
        .dirty_chunks
        .iter()
        .map(|(x, z)| format!("{x},{z}"))
        .collect::<Vec<_>>()
        .join(";");
    println!("case\tdirty");
    println!("interactive-replay\t{dirty}");
    Ok(true)
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("light_replay_dirty_probe: {error}");
            ExitCode::from(2)
        }
    }
}
