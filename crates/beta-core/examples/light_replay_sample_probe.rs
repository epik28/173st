//! Native sampled-light comparison for the recorded 2026-11-11 replay.
//!
//! One case slice of the pinned native capture is read from stdin. Each case
//! carries a complete native pre-edit snapshot, the 5x5x5 `sample` neighbourhood
//! captured before and after the edit, and the native combined light used when
//! drawing those cells (`fd.a(x,y,z,false)`). The probe rebuilds the Rust scene
//! from the same native pre-edit state, applies the single edit and relights it,
//! then compares Rust's combined light with the native sampled brightness.
//!
//! This is a CPU-only comparison. No GPU buffer, camera, viewport or user save
//! is involved; the source world is never opened by this probe.

use beta_core::{
    block::{BlockScene, BlockSceneBounds, BlockSceneChunk, MAX_RELIGHT_CELLS},
    chunk::{BlockData, ChunkData},
    light::{combined_light, emission_level, opacity_level},
};
use std::{
    collections::BTreeMap,
    io::{self, Read},
    process::ExitCode,
};

type Position = (i32, i32, i32);
type Snapshot = BTreeMap<Position, BlockData>;

struct Edit {
    phase: String,
    position: Position,
    id: u8,
    metadata: u8,
}

struct Sample {
    phase: String,
    position: Position,
    id: u8,
    metadata: u8,
    opacity: u8,
    emission: u8,
    sky: u8,
    block_light: u8,
    combined: u8,
}

#[derive(Default)]
struct Case {
    domain_seen: bool,
    default_sky_y0: u8,
    snapshots: BTreeMap<String, Snapshot>,
    edits: Vec<Edit>,
    samples: Vec<Sample>,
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
    for (number, line) in text.lines().enumerate() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let row: Vec<_> = line.split('\t').collect();
        match row.first().copied() {
            Some("case") if row.len() >= 2 => {}
            Some("domain") if row.len() >= 3 => {
                let fields: BTreeMap<_, _> = row[2..]
                    .iter()
                    .map(|field| field.split_once('=').ok_or("invalid domain field"))
                    .collect::<Result<_, _>>()?;
                for (key, value) in [
                    ("chunks_x", "-1,0,1"),
                    ("chunks_z", "-1,0,1"),
                    ("y", "0..127"),
                    ("default_block", "0"),
                    ("default_meta", "0"),
                    ("default_block_light", "0"),
                ] {
                    if fields.get(key) != Some(&value) {
                        return Err(format!("unsupported domain: {key}").into());
                    }
                }
                case.default_sky_y0 = match fields.get("default_sky").copied() {
                    Some("0@y0;15@y1..127(native-lm.c-all-air)") => 0,
                    _ => return Err("unsupported default skylight".into()),
                };
                if case.domain_seen {
                    return Err("duplicate domain".into());
                }
                case.domain_seen = true;
            }
            Some("snapshot") if row.len() == 4 => {
                let digest = row[3]
                    .strip_prefix("sha256=")
                    .ok_or("missing snapshot digest")?;
                if !case.domain_seen
                    || digest.len() != 64
                    || !digest.bytes().all(|byte| byte.is_ascii_hexdigit())
                    || case
                        .snapshots
                        .insert(row[2].into(), Snapshot::new())
                        .is_some()
                {
                    return Err("invalid or duplicate snapshot header".into());
                }
            }
            Some("state") if row.len() == 10 => {
                let point = position(&row[3..6])?;
                let value = BlockData {
                    id: row[6].parse()?,
                    metadata: row[7].parse()?,
                    block_light: row[8].parse()?,
                    sky_light: row[9].parse()?,
                };
                if value.metadata > 15 || value.block_light > 15 || value.sky_light > 15 {
                    return Err("native nibble outside 0..15".into());
                }
                if case
                    .snapshots
                    .get_mut(row[2])
                    .ok_or("state precedes snapshot header")?
                    .insert(point, value)
                    .is_some()
                {
                    return Err("duplicate state coordinate in native snapshot".into());
                }
            }
            Some("edit") if row.len() == 9 => {
                if !matches!(row[3], "place" | "remove") {
                    return Err("unknown edit operation".into());
                }
                let edit = Edit {
                    phase: row[2].into(),
                    position: position(&row[4..7])?,
                    id: row[7].parse()?,
                    metadata: row[8].parse()?,
                };
                if edit.metadata > 15 || edit.phase == "before" {
                    return Err("invalid edit phase".into());
                }
                case.edits.push(edit);
            }
            Some("sample") if row.len() == 13 => {
                let sample = Sample {
                    phase: row[2].into(),
                    position: position(&row[3..6])?,
                    id: row[6].parse()?,
                    metadata: row[7].parse()?,
                    opacity: row[8].parse()?,
                    emission: row[9].parse()?,
                    sky: row[10].parse()?,
                    block_light: row[11].parse()?,
                    combined: row[12].parse()?,
                };
                if sample.metadata > 15
                    || sample.emission > 15
                    || sample.sky > 15
                    || sample.block_light > 15
                    || sample.combined > 15
                {
                    return Err("native sample nibble outside 0..15".into());
                }
                case.samples.push(sample);
            }
            // Native height/delta evidence is pinned by independent audits.
            Some("seed" | "height" | "delta" | "hdelta") => {}
            _ => return Err(format!("unknown row at line {}", number + 1).into()),
        }
    }
    if case.edits.len() != 1 {
        return Err("one case slice must contain exactly one edit".into());
    }
    Ok(case)
}

fn expected(snapshot: &Snapshot, point: Position, default_sky_y0: u8) -> BlockData {
    snapshot.get(&point).copied().unwrap_or(BlockData {
        sky_light: if point.1 == 0 { default_sky_y0 } else { 15 },
        ..BlockData::default()
    })
}

fn edited_scene(
    snapshot: &Snapshot,
    default_sky_y0: u8,
    edit: &Edit,
) -> Result<BlockScene, Box<dyn std::error::Error>> {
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
                        let mut value = expected(snapshot, point, default_sky_y0);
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
    Ok(BlockScene::new(
        BlockSceneBounds::new(-1, -1, 3, 3)?,
        chunks,
    )?)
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
    let edit = &case.edits[0];
    let before = case
        .snapshots
        .get("before")
        .ok_or("missing native pre-edit snapshot")?;

    // edited_scene already applies the single edit directly to the block
    // array, exactly as the accepted sequence probe does for its first edit;
    // no BlockHit synthesis is needed for a saved-world block here.
    let mut scene = edited_scene(before, case.default_sky_y0, edit)?;
    scene.relight(edit.position, MAX_RELIGHT_CELLS, |id, _| {
        (opacity_level(id), emission_level(id))
    })?;

    let (mut light, mut ids, mut metadata, mut material, mut combined) = (0, 0, 0, 0, 0);
    let mut counted = 0;
    let mut printed = 0;
    println!(
        "case\tphase\tsamples\tlight_mismatches\tid_mismatches\tmetadata_mismatches\tmaterial_mismatches\tcombined_mismatches"
    );
    for sample in case
        .samples
        .iter()
        .filter(|sample| sample.phase == "before" || sample.phase == edit.phase)
    {
        counted += 1;
        let rust = if sample.phase == "before" {
            expected(before, sample.position, case.default_sky_y0)
        } else {
            scene
                .block(sample.position.0, sample.position.1, sample.position.2)?
                .ok_or("missing loaded sample cell")?
        };
        let light_diff = rust.sky_light != sample.sky || rust.block_light != sample.block_light;
        let id_diff = rust.id != sample.id;
        let metadata_diff = rust.metadata != sample.metadata;
        let material_diff =
            opacity_level(rust.id) != sample.opacity || emission_level(rust.id) != sample.emission;
        let combined_diff = combined_light(rust.block_light, rust.sky_light, 0)? != sample.combined;
        light += usize::from(light_diff);
        ids += usize::from(id_diff);
        metadata += usize::from(metadata_diff);
        material += usize::from(material_diff);
        combined += usize::from(combined_diff);
        if (light_diff || id_diff || metadata_diff || material_diff || combined_diff) && printed < 8
        {
            eprintln!(
                "{}/{} {:?}: native id/meta/sky/block/combined={}/{}/{}/{}/{} rust={}/{}/{}/{} opacity/emission native={}/{} rust={}/{}",
                edit.phase,
                sample.phase,
                sample.position,
                sample.id,
                sample.metadata,
                sample.sky,
                sample.block_light,
                sample.combined,
                rust.id,
                rust.metadata,
                rust.sky_light,
                rust.block_light,
                sample.opacity,
                sample.emission,
                opacity_level(rust.id),
                emission_level(rust.id),
            );
            printed += 1;
        }
    }
    if counted == 0 {
        return Err("no native samples in the case slice".into());
    }
    println!(
        "interactive-replay\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        edit.phase, counted, light, ids, metadata, material, combined
    );
    eprintln!(
        "Scope: native sampled combined light vs Rust relight in a 5x5x5 neighbourhood; no GPU, camera or viewport."
    );
    Ok(light == 0 && ids == 0 && material == 0 && combined == 0)
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("light_replay_sample_probe: {error}");
            ExitCode::from(2)
        }
    }
}
