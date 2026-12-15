//! Strict SAVE-002-A01 core probe.
//!
//! Reads the frozen `tests/fixtures/save-full/full.tsv` corpus from stdin and
//! replays the native full-save quit path for every case on its disposable
//! `case-<id>-rust/world` copy using only `beta_core` primitives:
//!
//! * load the 25 chunks of the 5x5 scene and `level.dat`;
//! * apply the corpus clock/weather, block edits (native `lm.a` HeightMap
//!   replay), the full `gs.d` player and the `ei.a(List)` level writer;
//! * run `while (!fd.a(i++)) {}`: `D()` writes `level.dat` first, then
//!   `kx.a(false, null)` saves at most two dirty chunks per call in native
//!   local-slot order through one multi-region transaction;
//! * reload the written copy through the original read path, continue the
//!   session with one more edit+save+reload, and optionally run the
//!   `second-save` accumulation without re-reading `ei`.
//!
//! Stdout is one raw row per case in the `save_full_run.py` protocol
//! (`case_id row_point point_last_played point_size_on_disk first_alloc_delta
//! second_alloc_delta point_level_old_status new_region_status reload_native
//! retained_dir`). The `--audit` JSON additionally carries the canonical
//! 11-column row of each case (the same projection `save_full_corpus.py`
//! computes) plus every value the canonicalizer reads.
//!
//! All rows are accumulated in memory: any late validation error leaves
//! stdout empty, reports on stderr and exits non-zero. The pristine input copy
//! is only read and is re-hashed at the end.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::{Read, Write as _};
use std::path::{Path, PathBuf};

use beta_core::chunk::{BlockData, ChunkData};
use beta_core::height_map::{apply_height_after_block_edit, scan_chunk_height_map};
use beta_core::light::opacity_level;
use beta_core::nbt::{Limits, Tag};
use beta_core::region::{RegionFile, RegionLimits};
use beta_core::region_edit::{NativeRegionState, NativeRegionTransaction, native_timestamp};
use beta_core::save::{
    NativeChunkSaveState, NativeChunkState, NativeLevelState, NativePlayerState, chunks_projection,
    last_played_status, level_dat_old_status, level_data_fields, level_known_sha256,
    named_tag_sha256, native_chunk_nbt, native_level_gzip, native_player_tag, native_quit_plan,
    new_region_status, read_level_root, regions_projection, sha256_hex, size_on_disk_status,
    size_on_disk_with_allocation,
};
use beta_core::world::{LoadedChunk, load_chunk_nbt};

const INPUT_FILES: [&str; 5] = [
    "level.dat",
    "region/r.-1.-1.mcr",
    "region/r.-1.0.mcr",
    "region/r.0.-1.mcr",
    "region/r.0.0.mcr",
];
const INPUT_MARKER: &str = "SAVE-002 copied inputs\n";
const CASE_MARKER: &str = "SAVE-002 case copy\n";
const SCENE_MIN: i32 = -3;
const SCENE_MAX: i32 = 1;
const MAX_INPUT_BYTES: usize = 1 << 20;
const MANDATORY: [&str; 10] = [
    "all25",
    "cross-region",
    "entity",
    "player",
    "both",
    "no-edit",
    "metadata",
    "new-region",
    "tile-entity",
    "second-save",
];

fn chunk_slot(cx: i32, cz: i32) -> usize {
    ((cx & 31) + 32 * (cz & 31)) as usize
}

fn scene_chunks() -> impl Iterator<Item = (i32, i32)> {
    (SCENE_MIN..=SCENE_MAX).flat_map(|cz| (SCENE_MIN..=SCENE_MAX).map(move |cx| (cx, cz)))
}

#[derive(Debug, Clone)]
struct Edit {
    cx: i32,
    cz: i32,
    x: i32,
    y: i32,
    z: i32,
    old_id: i32,
    new_id: i32,
    old_meta: i32,
    new_meta: i32,
}

#[derive(Debug, Clone)]
struct PlayerSpec {
    pos: [f64; 3],
    yaw: f32,
    pitch: f32,
    motion: [f64; 3],
    fall: f32,
    fire: i32,
    air: i32,
    on_ground: bool,
    health: i32,
    hurt: i32,
    death: i32,
    attack: i32,
    dimension: i32,
    sleeping: bool,
    sleep_timer: i32,
    spawn: Option<[i32; 3]>,
    inventory: Vec<[i32; 4]>,
}

#[derive(Debug, Clone)]
struct Inject {
    fixture: String,
    cx: i32,
    cz: i32,
}

#[derive(Debug, Clone)]
struct Case {
    id: String,
    edits: Vec<Edit>,
    player: Option<PlayerSpec>,
    clock: Option<i64>,
    weather: Option<[i32; 4]>,
    drop_region: Option<[i32; 2]>,
    inject: Option<Inject>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse_args(&args).and_then(|config| {
        let mut raw = Vec::new();
        if std::io::stdin()
            .take((MAX_INPUT_BYTES + 1) as u64)
            .read_to_end(&mut raw)
            .is_err()
        {
            return Err("stdin: read failed".to_owned());
        }
        execute(&config, &raw)
    }) {
        Ok(output) => {
            let stdout = std::io::stdout();
            let mut handle = stdout.lock();
            if handle.write_all(output.as_bytes()).is_err() {
                std::process::exit(1);
            }
        }
        Err(error) => {
            eprintln!("save_full_core_probe: {error}");
            std::process::exit(2);
        }
    }
}

#[derive(Debug)]
struct Config {
    pristine: PathBuf,
    work_root: PathBuf,
    retained: PathBuf,
    audit: PathBuf,
    now_ms: Option<i64>,
}

fn parse_args(args: &[String]) -> Result<Config, String> {
    let mut pristine = None;
    let mut work_root = None;
    let mut retained = None;
    let mut audit = None;
    let mut now_ms = None;
    let mut index = 0;
    while index < args.len() {
        let flag = args[index].as_str();
        let value = args
            .get(index + 1)
            .ok_or_else(|| format!("missing value for {flag}"))?;
        let slot = match flag {
            "--pristine" => &mut pristine,
            "--work-root" => &mut work_root,
            "--retained" => &mut retained,
            "--audit" => &mut audit,
            "--now-ms" => &mut now_ms,
            other => return Err(format!("unknown argument {other:?}")),
        };
        if slot.is_some() {
            return Err(format!("duplicate argument {flag}"));
        }
        *slot = Some(value.clone());
        index += 2;
    }
    let now_ms = match now_ms {
        None => None,
        Some(text) => {
            if !canonical_integer(&text) {
                return Err("--now-ms must be a canonical integer".to_owned());
            }
            let value: i64 = text
                .parse()
                .map_err(|_| "--now-ms outside i64".to_owned())?;
            if value < 0 {
                return Err("--now-ms must not be negative".to_owned());
            }
            Some(value)
        }
    };
    Ok(Config {
        pristine: PathBuf::from(pristine.ok_or("missing --pristine")?),
        work_root: PathBuf::from(work_root.ok_or("missing --work-root")?),
        retained: PathBuf::from(retained.ok_or("missing --retained")?),
        audit: PathBuf::from(audit.ok_or("missing --audit")?),
        now_ms,
    })
}

fn canonical_integer(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    !digits.is_empty()
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && (digits.len() == 1 || !digits.starts_with('0'))
        && !(text.starts_with('-') && digits == "0")
}

fn parse_int(text: &str, line: usize) -> Result<i32, String> {
    if !canonical_integer(text) {
        return Err(format!("corpus line {line}: non-canonical integer"));
    }
    text.parse()
        .map_err(|_| format!("corpus line {line}: integer overflow"))
}

fn parse_long(text: &str, line: usize) -> Result<i64, String> {
    if !canonical_integer(text) {
        return Err(format!("corpus line {line}: non-canonical integer"));
    }
    text.parse()
        .map_err(|_| format!("corpus line {line}: integer overflow"))
}

fn parse_hex_double(text: &str, line: usize) -> Result<f64, String> {
    if text.len() != 16
        || !text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(format!("corpus line {line}: invalid f64 bits"));
    }
    let bits = u64::from_str_radix(text, 16)
        .map_err(|_| format!("corpus line {line}: invalid f64 bits"))?;
    Ok(f64::from_bits(bits))
}

fn parse_hex_float(text: &str, line: usize) -> Result<f32, String> {
    if text.len() != 8
        || !text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(format!("corpus line {line}: invalid f32 bits"));
    }
    let bits = u32::from_str_radix(text, 16)
        .map_err(|_| format!("corpus line {line}: invalid f32 bits"))?;
    Ok(f32::from_bits(bits))
}

fn is_case_id(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

fn parse_corpus(raw: &[u8]) -> Result<Vec<Case>, String> {
    if raw.is_empty() {
        return Err("empty corpus".to_owned());
    }
    if raw.len() > MAX_INPUT_BYTES {
        return Err(format!("corpus exceeds {MAX_INPUT_BYTES} bytes"));
    }
    let text = std::str::from_utf8(raw).map_err(|error| format!("corpus is not UTF-8: {error}"))?;
    let mut cases: Vec<Case> = Vec::new();
    let mut closed: BTreeSet<String> = BTreeSet::new();
    let mut current: Option<String> = None;
    for (index, line) in text.split('\n').enumerate() {
        let number = index + 1;
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 2 || !is_case_id(fields[0]) {
            return Err(format!("corpus line {number}: invalid case id"));
        }
        let id = fields[0];
        if current.as_deref() != Some(id) {
            if let Some(old) = &current {
                closed.insert(old.clone());
            }
            if closed.contains(id) {
                return Err(format!(
                    "corpus line {number}: case rows are not contiguous"
                ));
            }
            current = Some(id.to_owned());
        }
        let case = match cases.iter_mut().find(|case| case.id == id) {
            Some(case) => case,
            None => {
                cases.push(Case {
                    id: id.to_owned(),
                    edits: Vec::new(),
                    player: None,
                    clock: None,
                    weather: None,
                    drop_region: None,
                    inject: None,
                });
                cases.last_mut().expect("just pushed")
            }
        };
        match fields[1] {
            "edit" => {
                if fields.len() != 9 && fields.len() != 11 {
                    return Err(format!("corpus line {number}: invalid edit row"));
                }
                let edit = Edit {
                    cx: parse_int(fields[2], number)?,
                    cz: parse_int(fields[3], number)?,
                    x: parse_int(fields[4], number)?,
                    y: parse_int(fields[5], number)?,
                    z: parse_int(fields[6], number)?,
                    old_id: parse_int(fields[7], number)?,
                    new_id: parse_int(fields[8], number)?,
                    old_meta: if fields.len() == 11 {
                        parse_int(fields[9], number)?
                    } else {
                        0
                    },
                    new_meta: if fields.len() == 11 {
                        parse_int(fields[10], number)?
                    } else {
                        0
                    },
                };
                if !(SCENE_MIN..=SCENE_MAX).contains(&edit.cx)
                    || !(SCENE_MIN..=SCENE_MAX).contains(&edit.cz)
                    || !(0..=15).contains(&edit.x)
                    || !(0..=127).contains(&edit.y)
                    || !(0..=15).contains(&edit.z)
                    || !(0..=255).contains(&edit.old_id)
                    || !(0..=255).contains(&edit.new_id)
                    || !(0..=15).contains(&edit.old_meta)
                    || !(0..=15).contains(&edit.new_meta)
                {
                    return Err(format!(
                        "corpus line {number}: edit outside the 5x5 scene contract"
                    ));
                }
                case.edits.push(edit);
            }
            "player" => {
                if case.player.is_some() {
                    return Err(format!("corpus line {number}: duplicate player row"));
                }
                let mut index = 2;
                let next = |index: &mut usize| -> Result<&str, String> {
                    let value = fields
                        .get(*index)
                        .ok_or_else(|| format!("corpus line {number}: truncated player row"))?;
                    *index += 1;
                    Ok(value)
                };
                let pos = [
                    parse_hex_double(next(&mut index)?, number)?,
                    parse_hex_double(next(&mut index)?, number)?,
                    parse_hex_double(next(&mut index)?, number)?,
                ];
                let yaw = parse_hex_float(next(&mut index)?, number)?;
                let pitch = parse_hex_float(next(&mut index)?, number)?;
                let motion = [
                    parse_hex_double(next(&mut index)?, number)?,
                    parse_hex_double(next(&mut index)?, number)?,
                    parse_hex_double(next(&mut index)?, number)?,
                ];
                let fall = parse_hex_float(next(&mut index)?, number)?;
                let fire = parse_int(next(&mut index)?, number)?;
                let air = parse_int(next(&mut index)?, number)?;
                let on_ground = parse_int(next(&mut index)?, number)?;
                let health = parse_int(next(&mut index)?, number)?;
                let hurt = parse_int(next(&mut index)?, number)?;
                let death = parse_int(next(&mut index)?, number)?;
                let attack = parse_int(next(&mut index)?, number)?;
                let dimension = parse_int(next(&mut index)?, number)?;
                let sleeping = parse_int(next(&mut index)?, number)?;
                let sleep_timer = parse_int(next(&mut index)?, number)?;
                let spawn_text = next(&mut index)?;
                let spawn = if spawn_text == "-" {
                    None
                } else {
                    Some([
                        parse_int(spawn_text, number)?,
                        parse_int(next(&mut index)?, number)?,
                        parse_int(next(&mut index)?, number)?,
                    ])
                };
                if index != fields.len() - 1 {
                    return Err(format!("corpus line {number}: invalid player row width"));
                }
                if !(0..=1).contains(&on_ground)
                    || !(0..=1).contains(&sleeping)
                    || dimension != 0
                    || !(0..=32767).contains(&health)
                    || fire.abs() > 32767
                    || air.abs() > 32767
                    || hurt.abs() > 32767
                    || death.abs() > 32767
                    || attack.abs() > 32767
                    || sleep_timer.abs() > 32767
                {
                    return Err(format!(
                        "corpus line {number}: player scalar outside contract"
                    ));
                }
                let mut inventory: Vec<[i32; 4]> = Vec::new();
                for token in fields[index].split(';') {
                    if token.is_empty() && fields[index].is_empty() {
                        continue;
                    }
                    let parts: Vec<&str> = token.split(':').collect();
                    if parts.len() != 4 {
                        return Err(format!("corpus line {number}: invalid inventory token"));
                    }
                    let mut entry = [0_i32; 4];
                    for (slot, text) in entry.iter_mut().zip(&parts) {
                        *slot = parse_int(text, number)?;
                    }
                    let [slot, item_id, count, damage] = entry;
                    if !((0..=35).contains(&slot) || (100..=103).contains(&slot))
                        || !(0..=65535).contains(&item_id)
                        || !(1..=127).contains(&count)
                        || !(0..=255).contains(&damage)
                    {
                        return Err(format!("corpus line {number}: inventory outside contract"));
                    }
                    if inventory.iter().any(|other| other[0] == slot) {
                        return Err(format!("corpus line {number}: duplicate inventory slot"));
                    }
                    inventory.push(entry);
                }
                case.player = Some(PlayerSpec {
                    pos,
                    yaw,
                    pitch,
                    motion,
                    fall,
                    fire,
                    air,
                    on_ground: on_ground != 0,
                    health,
                    hurt,
                    death,
                    attack,
                    dimension,
                    sleeping: sleeping != 0,
                    sleep_timer,
                    spawn,
                    inventory,
                });
            }
            "clock" => {
                if fields.len() != 3 || case.clock.is_some() {
                    return Err(format!("corpus line {number}: invalid/duplicate clock row"));
                }
                case.clock = Some(parse_long(fields[2], number)?);
            }
            "weather" => {
                if fields.len() != 6 || case.weather.is_some() {
                    return Err(format!(
                        "corpus line {number}: invalid/duplicate weather row"
                    ));
                }
                let mut weather = [0_i32; 4];
                for (slot, text) in weather.iter_mut().zip(&fields[2..]) {
                    *slot = parse_int(text, number)?;
                }
                if !(0..=1).contains(&weather[1]) || !(0..=1).contains(&weather[3]) {
                    return Err(format!(
                        "corpus line {number}: weather flag outside contract"
                    ));
                }
                case.weather = Some(weather);
            }
            "setup" => {
                if fields.len() == 5 && fields[2] == "drop-region" {
                    if case.drop_region.is_some() {
                        return Err(format!("corpus line {number}: duplicate drop-region"));
                    }
                    case.drop_region =
                        Some([parse_int(fields[3], number)?, parse_int(fields[4], number)?]);
                } else if fields.len() == 6 && fields[2] == "inject-tile-entity" {
                    if case.inject.is_some() {
                        return Err(format!(
                            "corpus line {number}: duplicate inject-tile-entity"
                        ));
                    }
                    if !is_case_id(fields[5]) {
                        return Err(format!("corpus line {number}: invalid fixture id"));
                    }
                    let cx = parse_int(fields[3], number)?;
                    let cz = parse_int(fields[4], number)?;
                    if !(SCENE_MIN..=SCENE_MAX).contains(&cx)
                        || !(SCENE_MIN..=SCENE_MAX).contains(&cz)
                    {
                        return Err(format!(
                            "corpus line {number}: injected chunk outside the scene"
                        ));
                    }
                    case.inject = Some(Inject {
                        fixture: fields[5].to_owned(),
                        cx,
                        cz,
                    });
                } else {
                    return Err(format!("corpus line {number}: invalid setup row"));
                }
            }
            "case" => {
                if fields.len() != 2 {
                    return Err(format!("corpus line {number}: invalid case row"));
                }
            }
            other => return Err(format!("corpus line {number}: unknown kind {other}")),
        }
    }
    validate_cases(&cases)?;
    Ok(cases)
}

fn validate_cases(cases: &[Case]) -> Result<(), String> {
    let ids: Vec<&str> = cases.iter().map(|case| case.id.as_str()).collect();
    if ids != MANDATORY {
        return Err(format!("corpus case order must be {}", MANDATORY.join(",")));
    }
    for case in cases {
        match case.id.as_str() {
            "all25" => {
                if case.edits.len() != 25 {
                    return Err("all25 must edit all 25 chunks".to_owned());
                }
                let seen: BTreeSet<(i32, i32)> =
                    case.edits.iter().map(|edit| (edit.cx, edit.cz)).collect();
                if seen.len() != 25 || seen != scene_chunks().collect() {
                    return Err("all25 must edit each chunk exactly once".to_owned());
                }
            }
            "cross-region" => {
                if case.edits.len() != 4 {
                    return Err("cross-region must edit four chunks".to_owned());
                }
                let seen: BTreeSet<(i32, i32)> =
                    case.edits.iter().map(|edit| (edit.cx, edit.cz)).collect();
                let expected: BTreeSet<(i32, i32)> =
                    [(-1, -1), (0, -1), (-1, 0), (0, 0)].into_iter().collect();
                if seen != expected {
                    return Err("cross-region chunks".to_owned());
                }
            }
            "entity" => {
                if case.edits.len() != 1 || (case.edits[0].cx, case.edits[0].cz) != (0, -3) {
                    return Err("entity must edit chunk (0,-3)".to_owned());
                }
                if case.player.is_some() {
                    return Err("entity case has no player row".to_owned());
                }
            }
            "player" => {
                if !case.edits.is_empty() || case.player.is_none() {
                    return Err("player case".to_owned());
                }
                if case.clock.is_some()
                    || case.weather.is_some()
                    || case.drop_region.is_some()
                    || case.inject.is_some()
                {
                    return Err("player case has no setup rows".to_owned());
                }
            }
            "both" => {
                if case.edits.len() < 2
                    || case.player.is_none()
                    || case.clock.is_none()
                    || case.weather.is_none()
                {
                    return Err("both case".to_owned());
                }
            }
            "no-edit" => {
                if !case.edits.is_empty()
                    || case.player.is_some()
                    || case.clock.is_some()
                    || case.weather.is_some()
                    || case.drop_region.is_some()
                    || case.inject.is_some()
                {
                    return Err("no-edit case".to_owned());
                }
            }
            "metadata" => {
                if case.edits.len() != 1 {
                    return Err("metadata case".to_owned());
                }
                let edit = &case.edits[0];
                if edit.old_id != edit.new_id || edit.old_meta == edit.new_meta {
                    return Err("metadata edit must be metadata-only".to_owned());
                }
            }
            "new-region" => {
                if case.drop_region != Some([0, 0]) {
                    return Err("new-region must drop region 0,0".to_owned());
                }
                if !case
                    .edits
                    .iter()
                    .any(|edit| edit.cx >> 5 == 0 && edit.cz >> 5 == 0)
                {
                    return Err("new-region must edit a chunk of region 0,0".to_owned());
                }
            }
            "tile-entity" => {
                let inject = case.inject.as_ref().ok_or("tile-entity injection")?;
                if inject.cx != 1 || inject.cz != 1 {
                    return Err("tile-entity injection".to_owned());
                }
                if !case.edits.iter().any(|edit| edit.cx == 1 && edit.cz == 1) {
                    return Err("tile-entity must edit the injected chunk".to_owned());
                }
            }
            "second-save" => {
                if case.edits.len() != 2 {
                    return Err("second-save needs two edits".to_owned());
                }
                let (a, b) = (&case.edits[0], &case.edits[1]);
                if (a.cx, a.cz) != (b.cx, b.cz) || (a.x, a.y, a.z) == (b.x, b.y, b.z) {
                    return Err("second-save edits must differ".to_owned());
                }
            }
            other => return Err(format!("unexpected case {other}")),
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Small filesystem helpers

fn is_symlink(path: &Path) -> bool {
    path.symlink_metadata()
        .map(|meta| meta.file_type().is_symlink())
        .unwrap_or(false)
}

fn read_regular(path: &Path) -> Result<Vec<u8>, String> {
    if is_symlink(path) || !path.is_file() {
        return Err(format!("missing or unsafe file: {}", path.display()));
    }
    std::fs::read(path).map_err(|error| format!("read {}: {error}", path.display()))
}

fn read_optional_regular(path: &Path) -> Result<Option<Vec<u8>>, String> {
    if !path.exists() {
        return Ok(None);
    }
    read_regular(path).map(Some)
}

fn write_regular(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if is_symlink(path) {
        return Err(format!("refusing to write symlink: {}", path.display()));
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)
        .map_err(|error| format!("write {}: {error}", path.display()))?;
    file.write_all(bytes)
        .map_err(|error| format!("write {}: {error}", path.display()))
}

fn canonical_dir(path: &Path) -> Result<PathBuf, String> {
    let resolved =
        std::fs::canonicalize(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if !resolved.is_dir() {
        return Err(format!("{} is not a directory", path.display()));
    }
    Ok(resolved)
}

fn wall_clock_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

fn region_files(world: &Path) -> Result<Vec<String>, String> {
    let region = world.join("region");
    if !region.is_dir() {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for entry in
        std::fs::read_dir(&region).map_err(|error| format!("{}: {error}", region.display()))?
    {
        let entry = entry.map_err(|error| format!("{}: {error}", region.display()))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("r.") && name.ends_with(".mcr") && entry.path().is_file() {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

/// Native `fm.a` rotation: write `level.dat_new`, then
/// `level.dat_old` := `level.dat`, `level.dat` := `level.dat_new`.
fn rotate_level_dat(dir: &Path, bytes: &[u8]) -> Result<(), String> {
    let new_path = dir.join("level.dat_new");
    let old_path = dir.join("level.dat_old");
    let level_path = dir.join("level.dat");
    write_regular(&new_path, bytes)?;
    if old_path.exists() {
        std::fs::remove_file(&old_path)
            .map_err(|error| format!("remove {}: {error}", old_path.display()))?;
    }
    if level_path.exists() {
        std::fs::rename(&level_path, &old_path)
            .map_err(|error| format!("rename {}: {error}", level_path.display()))?;
    }
    if level_path.exists() {
        std::fs::remove_file(&level_path)
            .map_err(|error| format!("remove {}: {error}", level_path.display()))?;
    }
    std::fs::rename(&new_path, &level_path)
        .map_err(|error| format!("rename {}: {error}", new_path.display()))?;
    if new_path.exists() {
        std::fs::remove_file(&new_path)
            .map_err(|error| format!("remove {}: {error}", new_path.display()))?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Live world session

struct LiveChunk {
    x: i32,
    z: i32,
    data: ChunkData,
    height_map: [u8; 256],
    entities: Vec<Tag>,
    tile_entities: Vec<Tag>,
    terrain_populated: bool,
    dirty: bool,
    entity_dirty: bool,
    last_save: i64,
    save_disabled: bool,
}

impl LiveChunk {
    fn from_loaded(loaded: LoadedChunk, time: i64) -> Self {
        let entity_dirty = !loaded.entities.is_empty();
        Self {
            x: loaded.x,
            z: loaded.z,
            data: loaded.data,
            height_map: loaded.height_map,
            entities: loaded.entities,
            tile_entities: loaded.tile_entities,
            terrain_populated: loaded.terrain_populated,
            dirty: false,
            entity_dirty,
            last_save: time,
            save_disabled: false,
        }
    }

    fn save_state(&self) -> NativeChunkSaveState {
        NativeChunkSaveState {
            dirty: self.dirty,
            entity_dirty: self.entity_dirty,
            last_save: self.last_save,
            save_disabled: self.save_disabled,
        }
    }
}

struct World {
    dir: PathBuf,
    level: NativeLevelState,
    player: Option<NativePlayerState>,
    chunks: Vec<Option<LiveChunk>>,
    regions: NativeRegionTransaction,
    now_ms: i64,
    time: i64,
}

impl World {
    fn write_level(&mut self) -> Result<(), String> {
        self.level.version = beta_core::save::NATIVE_LEVEL_VERSION;
        // Native `ei.a(nu, nu)` always writes the wall clock, not the stored value.
        self.level.last_played = self.now_ms;
        let player_tag = match &self.player {
            Some(player) => Some(native_player_tag(player).map_err(|error| error.to_string())?),
            None => None,
        };
        let bytes = native_level_gzip(&self.level, player_tag.as_ref())
            .map_err(|error| error.to_string())?;
        rotate_level_dat(&self.dir, &bytes)
    }

    fn save_chunk(&mut self, slot: usize) -> Result<(), String> {
        let (cx, cz, nbt) = {
            let chunk = self
                .chunks
                .get(slot)
                .and_then(Option::as_ref)
                .ok_or_else(|| format!("chunk slot {slot} is absent"))?;
            let state = NativeChunkState {
                x: chunk.x,
                z: chunk.z,
                last_update: self.time,
                terrain_populated: chunk.terrain_populated,
                data: &chunk.data,
                height_map: &chunk.height_map,
                entities: &chunk.entities,
                tile_entities: &chunk.tile_entities,
            };
            (
                chunk.x,
                chunk.z,
                native_chunk_nbt(&state).map_err(|error| error.to_string())?,
            )
        };
        let written = self
            .regions
            .save_chunk(
                cx,
                cz,
                &nbt,
                native_timestamp(self.now_ms),
                RegionLimits::default(),
            )
            .map_err(|error| format!("region save {cx},{cz}: {error}"))?;
        self.level.size_on_disk =
            size_on_disk_with_allocation(self.level.size_on_disk, written.allocation_delta_bytes)
                .map_err(|error| error.to_string())?;
        Ok(())
    }

    fn quit_loop(&mut self, expected_base: Option<i64>) -> Result<i64, String> {
        let before = self.level.size_on_disk;
        if let Some(base) = expected_base
            && base >= 0
            && before != base
        {
            return Err(format!(
                "in-memory SizeOnDisk {before} does not match the expected accumulation {base}"
            ));
        }
        let states: Vec<Option<NativeChunkSaveState>> = self
            .chunks
            .iter()
            .map(|chunk| chunk.as_ref().map(LiveChunk::save_state))
            .collect();
        let plan = native_quit_plan(&states, self.time);
        for call in &plan {
            if call.write_level {
                self.write_level()?;
            }
            for slot in &call.saved {
                self.save_chunk(*slot)?;
                let chunk = self.chunks[*slot].as_mut().expect("planned slot exists");
                chunk.dirty = false;
                chunk.last_save = self.time;
            }
        }
        let after = self.level.size_on_disk;
        if after < before {
            return Err("SizeOnDisk delta became negative".to_owned());
        }
        Ok(after - before)
    }

    fn flush_regions(&self) -> Result<(), String> {
        let region_dir = self.dir.join("region");
        std::fs::create_dir_all(&region_dir)
            .map_err(|error| format!("{}: {error}", region_dir.display()))?;
        for (rx, rz) in self.regions.region_keys() {
            let state = self.regions.get(rx, rz).expect("just listed");
            write_regular(&region_dir.join(format!("r.{rx}.{rz}.mcr")), state.bytes())?;
        }
        Ok(())
    }

    fn copy_save(&self, target: &Path) -> Result<(), String> {
        std::fs::create_dir_all(target.join("region"))
            .map_err(|error| format!("{}: {error}", target.display()))?;
        let level = self.dir.join("level.dat");
        std::fs::copy(&level, target.join("level.dat"))
            .map_err(|error| format!("copy {}: {error}", level.display()))?;
        let old = self.dir.join("level.dat_old");
        if old.is_file() {
            std::fs::copy(&old, target.join("level.dat_old"))
                .map_err(|error| format!("copy {}: {error}", old.display()))?;
        }
        for name in region_files(&self.dir)? {
            let source = self.dir.join("region").join(&name);
            std::fs::copy(&source, target.join("region").join(&name))
                .map_err(|error| format!("copy {}: {error}", source.display()))?;
        }
        Ok(())
    }

    fn read_level_meta(&self) -> Result<NativeLevelState, String> {
        let bytes = read_regular(&self.dir.join("level.dat"))?;
        let root = read_level_root(&bytes).map_err(|error| error.to_string())?;
        let fields = level_data_fields(&root).map_err(|error| error.to_string())?;
        NativeLevelState::from_data_fields(fields).map_err(|error| error.to_string())
    }

    fn load_chunk_from_disk(&self, cx: i32, cz: i32) -> Result<Option<LoadedChunk>, String> {
        let path = self
            .dir
            .join(format!("region/r.{}.{}.mcr", cx >> 5, cz >> 5));
        if !path.is_file() {
            return Ok(None);
        }
        let bytes = read_regular(&path)?;
        let region = RegionFile::open(&bytes, RegionLimits::default())
            .map_err(|error| format!("region {cx},{cz}: {error}"))?;
        let Some(record) = region
            .read_local((cx & 31) as u8, (cz & 31) as u8)
            .map_err(|error| format!("region {cx},{cz}: {error}"))?
        else {
            return Ok(None);
        };
        load_chunk_nbt(record.nbt, (cx, cz), Limits::default())
            .map(Some)
            .map_err(|error| format!("chunk {cx},{cz}: {error}"))
    }
}

fn opacity_table() -> [u8; 256] {
    let mut table = [0_u8; 256];
    for (index, slot) in table.iter_mut().enumerate() {
        *slot = opacity_level(index as u8);
    }
    table
}

fn native_player_from_spec(spec: &PlayerSpec) -> NativePlayerState {
    NativePlayerState {
        pos: spec.pos,
        motion: spec.motion,
        rotation: [spec.yaw, spec.pitch],
        fall_distance: spec.fall,
        fire: spec.fire,
        air: spec.air,
        on_ground: spec.on_ground,
        health: spec.health,
        hurt_time: spec.hurt,
        death_time: spec.death,
        attack_time: spec.attack,
        inventory: spec
            .inventory
            .iter()
            .map(|entry| beta_core::save::NativeInventoryStack {
                slot: entry[0],
                id: entry[1],
                count: entry[2],
                damage: entry[3],
            })
            .collect(),
        dimension: spec.dimension,
        sleeping: spec.sleeping,
        sleep_timer: spec.sleep_timer,
        spawn: spec.spawn,
    }
}

fn apply_edit(
    chunks: &mut [Option<LiveChunk>],
    edit: &Edit,
    opacity: &[u8; 256],
    audit: &mut Vec<(String, String)>,
) -> Result<(), String> {
    let slot = chunk_slot(edit.cx, edit.cz);
    let chunk = chunks[slot]
        .as_mut()
        .ok_or_else(|| format!("edited chunk {},{} was not loaded", edit.cx, edit.cz))?;
    let block = chunk
        .data
        .get(edit.x as u8, edit.y as u8, edit.z as u8)
        .map_err(|error| error.to_string())?;
    if i32::from(block.id) != edit.old_id || i32::from(block.metadata) != edit.old_meta {
        return Err(format!(
            "source block differs at {},{} {},{},{}: {}/{} expected {}/{}",
            edit.cx,
            edit.cz,
            edit.x,
            edit.y,
            edit.z,
            block.id,
            block.metadata,
            edit.old_id,
            edit.old_meta
        ));
    }
    let key = format!("{},{}:{},{},{}", edit.cx, edit.cz, edit.x, edit.y, edit.z);
    if i32::from(block.id) == edit.new_id && i32::from(block.metadata) == edit.new_meta {
        audit.push((
            key,
            format!(
                "{}/{}->{}/{} unchanged",
                block.id, block.metadata, edit.new_id, edit.new_meta
            ),
        ));
        return Ok(());
    }
    chunk
        .data
        .set(
            edit.x as u8,
            edit.y as u8,
            edit.z as u8,
            BlockData {
                id: edit.new_id as u8,
                metadata: edit.new_meta as u8,
                ..block
            },
        )
        .map_err(|error| error.to_string())?;
    apply_height_after_block_edit(
        &mut chunk.height_map,
        chunk.data.raw_arrays().0,
        edit.x as usize,
        edit.y as usize,
        edit.z as usize,
        edit.new_id as u8,
        opacity,
    )
    .map_err(|error| error.to_string())?;
    chunk.dirty = true;
    audit.push((
        key,
        format!(
            "{}/{}->{}/{}",
            block.id, block.metadata, edit.new_id, edit.new_meta
        ),
    ));
    Ok(())
}

fn find_stone(chunk: &LiveChunk, case: &Case) -> Result<(u8, u8, u8), String> {
    for y in 0..128u8 {
        for z in 0..16u8 {
            for x in 0..16u8 {
                if chunk
                    .data
                    .get(x, y, z)
                    .map_err(|error| error.to_string())?
                    .id
                    != 1
                {
                    continue;
                }
                let excluded = case.edits.iter().any(|edit| {
                    edit.cx == chunk.x
                        && edit.cz == chunk.z
                        && edit.x == i32::from(x)
                        && edit.y == i32::from(y)
                        && edit.z == i32::from(z)
                });
                if !excluded {
                    return Ok((x, y, z));
                }
            }
        }
    }
    Err("no continuation stone".to_owned())
}

// ---------------------------------------------------------------------------
// Minimal JSON writer for the audit document

#[derive(Clone)]
enum Json {
    Null,
    Int(i64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

fn json_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 32 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

fn json_text(value: &Json) -> String {
    match value {
        Json::Null => "null".to_owned(),
        Json::Int(value) => value.to_string(),
        Json::Str(value) => format!("\"{}\"", json_escape(value)),
        Json::Arr(values) => format!(
            "[{}]",
            values.iter().map(json_text).collect::<Vec<_>>().join(",")
        ),
        Json::Obj(fields) => format!(
            "{{{}}}",
            fields
                .iter()
                .map(|(key, value)| format!("\"{}\":{}", json_escape(key), json_text(value)))
                .collect::<Vec<_>>()
                .join(",")
        ),
    }
}

fn json_str(value: &str) -> Json {
    Json::Str(value.to_owned())
}

fn json_opt_str(value: Option<&str>) -> Json {
    match value {
        Some(value) => Json::Str(value.to_owned()),
        None => Json::Null,
    }
}

fn json_opt_int(value: Option<i64>) -> Json {
    match value {
        Some(value) => Json::Int(value),
        None => Json::Null,
    }
}

fn json_str_list(values: &[String]) -> Json {
    Json::Arr(
        values
            .iter()
            .map(|value| Json::Str(value.clone()))
            .collect(),
    )
}

// ---------------------------------------------------------------------------
// Execution

fn execute(config: &Config, corpus: &[u8]) -> Result<String, String> {
    let cases = parse_corpus(corpus)?;
    let pristine = canonical_dir(&config.pristine)?;
    let work_root = canonical_dir(&config.work_root)?;
    let retained = canonical_dir(&config.retained)?;
    for (a, b, what) in [
        (&pristine, &work_root, "pristine/work-root"),
        (&pristine, &retained, "pristine/retained"),
        (&work_root, &retained, "work-root/retained"),
    ] {
        if a.starts_with(b) || b.starts_with(a) {
            return Err(format!("directories overlap: {what}"));
        }
    }
    let audit_parent = config
        .audit
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let audit_name = config
        .audit
        .file_name()
        .ok_or("--audit must name a file")?
        .to_owned();
    let audit_path = canonical_dir(audit_parent)?.join(audit_name);
    for (other, what) in [
        (&pristine, "pristine"),
        (&work_root, "work-root"),
        (&retained, "retained"),
    ] {
        if audit_path.starts_with(other) {
            return Err(format!("audit path overlaps {what}"));
        }
    }
    if is_symlink(&audit_path) || audit_path.exists() {
        return Err(format!(
            "audit output already exists: {}",
            audit_path.display()
        ));
    }

    let marker = read_regular(&pristine.join(".save-input-copy"))?;
    if marker != INPUT_MARKER.as_bytes() {
        return Err("pristine input copy marker is missing or invalid".to_owned());
    }
    let mut pristine_hashes = Vec::new();
    for name in INPUT_FILES {
        pristine_hashes.push((name, sha256_hex(&read_regular(&pristine.join(name))?)));
    }

    let mut rows = String::new();
    let mut audits: Vec<(String, Json)> = Vec::new();
    for case in &cases {
        let outcome = run_case(config, case, &work_root, &retained)?;
        rows.push_str(&outcome.row);
        rows.push('\n');
        audits.push((case.id.clone(), outcome.audit));
    }

    for (name, before) in &pristine_hashes {
        let after = sha256_hex(&read_regular(&pristine.join(name))?);
        if &after != before {
            return Err(format!("pristine input changed during run: {name}"));
        }
    }

    let pristine_after: Vec<(String, Json)> = pristine_hashes
        .iter()
        .map(|(name, hash)| ((*name).to_owned(), json_str(hash)))
        .collect();
    let document = Json::Obj(vec![
        ("side".to_owned(), json_str("rust")),
        ("probe".to_owned(), json_str("save_full_core_probe")),
        ("corpus_sha256".to_owned(), json_str(&sha256_hex(corpus))),
        (
            "pristine_hashes_before".to_owned(),
            Json::Obj(pristine_after.clone()),
        ),
        (
            "pristine_hashes_after".to_owned(),
            Json::Obj(pristine_after),
        ),
        ("cases".to_owned(), Json::Obj(audits)),
    ]);
    write_new_file(&audit_path, (json_text(&document) + "\n").as_bytes())?;
    Ok(rows)
}

fn write_new_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if is_symlink(path) || path.exists() {
        return Err(format!("output already exists: {}", path.display()));
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| format!("create {}: {error}", path.display()))?;
    file.write_all(bytes)
        .map_err(|error| format!("write {}: {error}", path.display()))
}

struct CaseOutcome {
    row: String,
    audit: Json,
}

#[allow(clippy::too_many_lines)]
fn run_case(
    config: &Config,
    case: &Case,
    work_root: &Path,
    retained_root: &Path,
) -> Result<CaseOutcome, String> {
    let started_ms = wall_clock_ms();
    let now_ms = config.now_ms.unwrap_or(started_ms);
    let world_dir = work_root
        .join(format!("case-{}-rust", case.id))
        .join("world");
    if is_symlink(&world_dir) || !world_dir.is_dir() {
        return Err(format!("{}: case world copy is missing", case.id));
    }
    if read_regular(&world_dir.join(".save-case-copy"))? != CASE_MARKER.as_bytes() {
        return Err(format!(
            "{}: case copy marker is missing or invalid",
            case.id
        ));
    }
    let retained_case = retained_root.join(&case.id);
    if retained_case.exists() {
        return Err(format!("{}: retained directory already exists", case.id));
    }
    std::fs::create_dir(&retained_case)
        .map_err(|error| format!("{}: {error}", retained_case.display()))?;

    let source_level_bytes = read_regular(&world_dir.join("level.dat"))?;
    let source_root = read_level_root(&source_level_bytes).map_err(|error| error.to_string())?;
    let source_fields = level_data_fields(&source_root)
        .map_err(|error| error.to_string())?
        .to_vec();
    let mut level =
        NativeLevelState::from_data_fields(&source_fields).map_err(|error| error.to_string())?;
    let source_last_played = level.last_played;
    let source_size_on_disk = level.size_on_disk;
    let source_level_sha = sha256_hex(&source_level_bytes);
    if let Some(clock) = case.clock {
        level.time = clock;
    }
    if let Some(weather) = case.weather {
        level.rain_time = weather[0];
        level.raining = weather[1] != 0;
        level.thunder_time = weather[2];
        level.thundering = weather[3] != 0;
    }
    let source_player_tag = source_fields
        .iter()
        .find(|(name, _)| name == "Player")
        .map(|(_, tag)| tag.clone());
    if case.player.is_some() && source_player_tag.is_none() {
        return Err(format!("{}: source Data.Player is absent", case.id));
    }
    let source_player_keys = if case.player.is_some() {
        match &source_player_tag {
            Some(Tag::Compound(fields)) => sorted_keys(fields),
            Some(_) => return Err(format!("{}: source Player is not a compound", case.id)),
            None => Vec::new(),
        }
    } else {
        Vec::new()
    };

    let region_names_before = region_files(&world_dir)?;
    let mut regions = NativeRegionTransaction::new();
    for (rx, rz) in [(-1, -1), (-1, 0), (0, -1), (0, 0)] {
        let path = world_dir.join(format!("region/r.{rx}.{rz}.mcr"));
        let bytes = read_regular(&path)?;
        let state = NativeRegionState::from_existing(bytes, RegionLimits::default())
            .map_err(|error| format!("region {rx},{rz}: {error}"))?;
        regions.insert(rx, rz, state);
    }

    let opacity = opacity_table();
    let mut chunks: Vec<Option<LiveChunk>> = (0..1024).map(|_| None).collect();
    let mut height_scan_mismatches = 0usize;
    for (cx, cz) in scene_chunks() {
        let state = regions
            .get(cx >> 5, cz >> 5)
            .ok_or_else(|| format!("{}: region for chunk {cx},{cz} is absent", case.id))?;
        let region = RegionFile::open(state.bytes(), RegionLimits::default())
            .map_err(|error| format!("region {},{ }: {error}", cx >> 5, cz >> 5))?;
        let record = region
            .read_local((cx & 31) as u8, (cz & 31) as u8)
            .map_err(|error| format!("chunk {cx},{cz}: {error}"))?
            .ok_or_else(|| format!("{}: source chunk absent {cx},{cz}", case.id))?;
        let loaded = load_chunk_nbt(record.nbt, (cx, cz), Limits::default())
            .map_err(|error| format!("chunk {cx},{cz}: {error}"))?;
        let (scan, _) = scan_chunk_height_map(loaded.data.raw_arrays().0, &opacity)
            .map_err(|error| error.to_string())?;
        height_scan_mismatches += scan
            .iter()
            .zip(loaded.height_map.iter())
            .filter(|(left, right)| left != right)
            .count();
        chunks[chunk_slot(cx, cz)] = Some(LiveChunk::from_loaded(loaded, level.time));
    }
    let time = level.time;

    let source_entities = if case.id == "entity" {
        chunks[chunk_slot(0, -3)]
            .as_ref()
            .map(|chunk| chunk.entities.len() as i64)
            .unwrap_or(-1)
    } else {
        -1
    };
    let source_tiles = match &case.inject {
        Some(inject) => chunks[chunk_slot(inject.cx, inject.cz)]
            .as_ref()
            .map(|chunk| chunk.tile_entities.len() as i64)
            .unwrap_or(-1),
        None => -1,
    };

    if let Some([rx, rz]) = case.drop_region {
        regions.remove(rx, rz);
        let path = world_dir.join(format!("region/r.{rx}.{rz}.mcr"));
        if !path.is_file() {
            return Err(format!("{}: drop-region target is absent", case.id));
        }
        std::fs::remove_file(&path)
            .map_err(|error| format!("remove {}: {error}", path.display()))?;
    }

    let mut edit_audit: Vec<(String, String)> = Vec::new();
    let first_pass = if case.id == "second-save" {
        case.edits.len() - 1
    } else {
        case.edits.len()
    };
    for edit in &case.edits[..first_pass] {
        apply_edit(&mut chunks, edit, &opacity, &mut edit_audit)?;
    }
    let player = case.player.as_ref().map(native_player_from_spec);

    let mut world = World {
        dir: world_dir.clone(),
        level,
        player,
        chunks,
        regions,
        now_ms,
        time,
    };

    let first_delta = world
        .quit_loop(Some(source_size_on_disk))
        .map_err(|error| format!("{}: first save: {error}", case.id))?;
    world.flush_regions()?;
    let first_level_bytes = read_regular(&world_dir.join("level.dat"))?;
    let first_level_sha = sha256_hex(&first_level_bytes);
    let first_old_sha =
        read_optional_regular(&world_dir.join("level.dat_old"))?.map(|bytes| sha256_hex(&bytes));
    let first_old_status = level_dat_old_status(
        first_old_sha.as_deref(),
        "first",
        &source_level_sha,
        &first_level_sha,
    )
    .to_owned();
    let first_last_played = data_long(&first_level_bytes, "LastPlayed")?;
    let first_size_on_disk = data_long(&first_level_bytes, "SizeOnDisk")?;
    world.copy_save(&retained_case.join("first"))?;

    let mut second_level_sha = None;
    let mut second_old_sha = None;
    let mut second_old_status = None;
    let mut second_last_played = None;
    let mut second_size_on_disk = None;
    let mut second_delta = -1i64;
    let point;
    let point_old_status;
    let point_last_played;
    let point_size_on_disk;

    if case.id == "second-save" {
        let last = &case.edits[case.edits.len() - 1];
        apply_edit(&mut world.chunks, last, &opacity, &mut edit_audit)?;
        if let Some(player) = world.player.as_mut() {
            player.health -= 1;
        }
        let accumulated = source_size_on_disk
            .checked_add(first_delta)
            .ok_or_else(|| format!("{}: SizeOnDisk accumulation overflows", case.id))?;
        second_delta = world
            .quit_loop(Some(accumulated))
            .map_err(|error| format!("{}: second save: {error}", case.id))?;
        world.flush_regions()?;
        let second_level_bytes = read_regular(&world_dir.join("level.dat"))?;
        let sha = sha256_hex(&second_level_bytes);
        let old = read_optional_regular(&world_dir.join("level.dat_old"))?
            .map(|bytes| sha256_hex(&bytes));
        let old_status = level_dat_old_status(
            old.as_deref(),
            "second",
            &source_level_sha,
            &first_level_sha,
        )
        .to_owned();
        second_last_played = Some(data_long(&second_level_bytes, "LastPlayed")?);
        second_size_on_disk = Some(data_long(&second_level_bytes, "SizeOnDisk")?);
        world.copy_save(&retained_case.join("second"))?;
        point = "second".to_owned();
        point_old_status = old_status.clone();
        point_last_played = second_last_played.expect("just captured");
        point_size_on_disk = second_size_on_disk.expect("just captured");
        second_level_sha = Some(sha);
        second_old_sha = old;
        second_old_status = Some(old_status);
    } else {
        point = "first".to_owned();
        point_old_status = first_old_status.clone();
        point_last_played = first_last_played;
        point_size_on_disk = first_size_on_disk;
    }

    let point_dir = retained_case.join(&point);
    let point_level_bytes = read_regular(&point_dir.join("level.dat"))?;
    let expected_point_sha = if point == "first" {
        &first_level_sha
    } else {
        second_level_sha.as_ref().expect("second captured")
    };
    if &sha256_hex(&point_level_bytes) != expected_point_sha {
        return Err(format!(
            "{}: row-point level.dat changed after capture",
            case.id
        ));
    }
    let point_meta = world.read_level_meta()?;
    if point_meta.last_played != point_last_played || point_meta.size_on_disk != point_size_on_disk
    {
        return Err(format!(
            "{}: row-point level.dat scalars changed after capture",
            case.id
        ));
    }
    world.level = point_meta;
    world.time = world.level.time;

    let mut written_player_keys = Vec::new();
    let mut dropped_player_fields = "-".to_owned();
    if case.player.is_some() {
        let point_fields = {
            let root = read_level_root(&point_level_bytes).map_err(|error| error.to_string())?;
            level_data_fields(&root)
                .map_err(|error| error.to_string())?
                .to_vec()
        };
        let written = point_fields
            .iter()
            .find(|(name, _)| name == "Player")
            .map(|(_, tag)| tag)
            .ok_or_else(|| format!("{}: written Player is absent", case.id))?;
        let expected_player = native_player_tag(world.player.as_ref().expect("player row"))
            .map_err(|error| error.to_string())?;
        let written_hash =
            named_tag_sha256("Player", written).map_err(|error| error.to_string())?;
        let expected_hash =
            named_tag_sha256("Player", &expected_player).map_err(|error| error.to_string())?;
        if written_hash != expected_hash {
            return Err(format!(
                "{}: reloaded player differs from the native writer",
                case.id
            ));
        }
        let Tag::Compound(fields) = written else {
            return Err(format!("{}: written Player is not a compound", case.id));
        };
        written_player_keys = sorted_keys(fields);
        let gone: Vec<String> = source_player_keys
            .iter()
            .filter(|key| !written_player_keys.contains(key))
            .cloned()
            .collect();
        if !gone.is_empty() {
            dropped_player_fields = gone.join(",");
        }
    }

    let affected: BTreeSet<(i32, i32)> = case.edits.iter().map(|edit| (edit.cx, edit.cz)).collect();
    for (cx, cz) in &affected {
        let loaded = world
            .load_chunk_from_disk(*cx, *cz)?
            .ok_or_else(|| format!("{}: reloaded chunk absent {cx},{cz}", case.id))?;
        for edit in case
            .edits
            .iter()
            .filter(|edit| edit.cx == *cx && edit.cz == *cz)
        {
            let block = loaded
                .data
                .get(edit.x as u8, edit.y as u8, edit.z as u8)
                .map_err(|error| error.to_string())?;
            if i32::from(block.id) != edit.new_id || i32::from(block.metadata) != edit.new_meta {
                return Err(format!(
                    "{}: edit missing after reload at {cx},{cz} {},{},{}",
                    case.id, edit.x, edit.y, edit.z
                ));
            }
        }
        world.chunks[chunk_slot(*cx, *cz)] = Some(LiveChunk::from_loaded(loaded, world.time));
    }
    let mut reload_tiles = -1i64;
    if let Some(inject) = &case.inject {
        let loaded = world
            .load_chunk_from_disk(inject.cx, inject.cz)?
            .ok_or_else(|| format!("{}: injected chunk absent after reload", case.id))?;
        if loaded.tile_entities.is_empty() {
            return Err(format!("{}: injected tile entity did not survive", case.id));
        }
        reload_tiles = loaded.tile_entities.len() as i64;
        world.chunks[chunk_slot(inject.cx, inject.cz)] =
            Some(LiveChunk::from_loaded(loaded, world.time));
    }
    let mut reload_entities = -1i64;
    if case.id == "entity" {
        let loaded = world
            .load_chunk_from_disk(0, -3)?
            .ok_or_else(|| format!("{}: entity chunk absent after reload", case.id))?;
        reload_entities = loaded.entities.len() as i64;
    }

    let mut second_edit_audit: Option<(String, String)> = None;
    if point != "second" {
        let loaded = world
            .load_chunk_from_disk(0, 0)?
            .ok_or_else(|| format!("{}: continuation chunk absent", case.id))?;
        world.chunks[chunk_slot(0, 0)] = Some(LiveChunk::from_loaded(loaded, world.time));
        let slot = chunk_slot(0, 0);
        let target = {
            let chunk = world.chunks[slot].as_ref().expect("just loaded");
            find_stone(chunk, case)?
        };
        {
            let chunk = world.chunks[slot].as_mut().expect("just loaded");
            chunk
                .data
                .set(
                    target.0,
                    target.1,
                    target.2,
                    BlockData {
                        id: 3,
                        metadata: 0,
                        ..chunk
                            .data
                            .get(target.0, target.1, target.2)
                            .map_err(|error| error.to_string())?
                    },
                )
                .map_err(|error| error.to_string())?;
            apply_height_after_block_edit(
                &mut chunk.height_map,
                chunk.data.raw_arrays().0,
                usize::from(target.0),
                usize::from(target.1),
                usize::from(target.2),
                3,
                &opacity,
            )
            .map_err(|error| error.to_string())?;
            chunk.dirty = true;
        }
        if let Some(player) = world.player.as_mut() {
            player.health -= 1;
        }
        world
            .quit_loop(None)
            .map_err(|error| format!("{}: continuation save: {error}", case.id))?;
        world.flush_regions()?;
        let meta3 = world.read_level_meta()?;
        world.level = meta3;
        world.time = world.level.time;
        if let Some(player) = &world.player {
            let bytes = read_regular(&world_dir.join("level.dat"))?;
            let root = read_level_root(&bytes).map_err(|error| error.to_string())?;
            let fields = level_data_fields(&root).map_err(|error| error.to_string())?;
            let written = fields
                .iter()
                .find(|(name, _)| name == "Player")
                .map(|(_, tag)| tag)
                .ok_or_else(|| format!("{}: continuation Player absent", case.id))?;
            let expected = native_player_tag(player).map_err(|error| error.to_string())?;
            let written_hash =
                named_tag_sha256("Player", written).map_err(|error| error.to_string())?;
            let expected_hash =
                named_tag_sha256("Player", &expected).map_err(|error| error.to_string())?;
            if written_hash != expected_hash {
                return Err(format!(
                    "{}: continuation player edit missing after reload",
                    case.id
                ));
            }
        }
        let reloaded = world
            .load_chunk_from_disk(0, 0)?
            .ok_or_else(|| format!("{}: continuation chunk absent after reload", case.id))?;
        let block = reloaded
            .data
            .get(target.0, target.1, target.2)
            .map_err(|error| error.to_string())?;
        if block.id != 3 {
            return Err(format!(
                "{}: continuation edit missing after reload",
                case.id
            ));
        }
        second_edit_audit = Some((
            "0,0".to_owned(),
            format!("{},{},{}", target.0, target.1, target.2),
        ));
    }

    let region_names_after = region_files(&world_dir)?;
    let new_region = if let Some([rx, rz]) = case.drop_region {
        let exists = world_dir.join(format!("region/r.{rx}.{rz}.mcr")).is_file();
        new_region_status(
            Some((rx, rz)),
            exists,
            &region_names_before,
            &region_names_after,
        )
        .to_owned()
    } else {
        new_region_status(None, false, &region_names_before, &region_names_after).to_owned()
    };

    let finished_ms = wall_clock_ms();
    let retained_absolute = std::fs::canonicalize(&retained_case)
        .map_err(|error| format!("{}: {error}", retained_case.display()))?
        .to_string_lossy()
        .into_owned();
    let row = [
        case.id.clone(),
        point.clone(),
        point_last_played.to_string(),
        point_size_on_disk.to_string(),
        first_delta.to_string(),
        second_delta.to_string(),
        point_old_status.clone(),
        new_region.clone(),
        "ok".to_owned(),
        retained_absolute,
    ]
    .join("\t");

    let canonical = canonical_row(
        &case.id,
        &point_dir,
        &point,
        source_last_played,
        source_size_on_disk,
        started_ms,
        finished_ms,
        first_delta,
        &source_level_sha,
        &first_level_sha,
        &point_old_status,
        &new_region,
    )?;

    let edits_json = Json::Obj(
        edit_audit
            .iter()
            .map(|(key, value)| (key.clone(), json_str(value)))
            .collect(),
    );
    let audit = Json::Obj(vec![
        ("case_id".to_owned(), json_str(&case.id)),
        ("canonical".to_owned(), json_str_list(&canonical)),
        (
            "row".to_owned(),
            json_str_list(&row.split('\t').map(str::to_owned).collect::<Vec<_>>()),
        ),
        ("row_point".to_owned(), json_str(&point)),
        (
            "source_last_played".to_owned(),
            Json::Int(source_last_played),
        ),
        (
            "source_size_on_disk".to_owned(),
            Json::Int(source_size_on_disk),
        ),
        (
            "source_level_sha256".to_owned(),
            json_str(&source_level_sha),
        ),
        ("started_ms".to_owned(), Json::Int(started_ms)),
        ("finished_ms".to_owned(), Json::Int(finished_ms)),
        ("first_level_sha256".to_owned(), json_str(&first_level_sha)),
        (
            "first_level_old_sha256".to_owned(),
            json_opt_str(first_old_sha.as_deref()),
        ),
        (
            "first_level_old_status".to_owned(),
            json_str(&first_old_status),
        ),
        (
            "first_written_last_played".to_owned(),
            Json::Int(first_last_played),
        ),
        (
            "first_written_size_on_disk".to_owned(),
            Json::Int(first_size_on_disk),
        ),
        ("first_alloc_delta".to_owned(), Json::Int(first_delta)),
        (
            "second_level_sha256".to_owned(),
            json_opt_str(second_level_sha.as_deref()),
        ),
        (
            "second_level_old_sha256".to_owned(),
            json_opt_str(second_old_sha.as_deref()),
        ),
        (
            "second_level_old_status".to_owned(),
            json_opt_str(second_old_status.as_deref()),
        ),
        (
            "second_written_last_played".to_owned(),
            json_opt_int(second_last_played),
        ),
        (
            "second_written_size_on_disk".to_owned(),
            json_opt_int(second_size_on_disk),
        ),
        ("second_alloc_delta".to_owned(), Json::Int(second_delta)),
        (
            "point_level_old_status".to_owned(),
            json_str(&point_old_status),
        ),
        ("new_region_status".to_owned(), json_str(&new_region)),
        (
            "region_files_before".to_owned(),
            json_str_list(&region_names_before),
        ),
        (
            "region_files_after".to_owned(),
            json_str_list(&region_names_after),
        ),
        (
            "inject_fixture".to_owned(),
            match &case.inject {
                Some(inject) => json_str(&inject.fixture),
                None => Json::Null,
            },
        ),
        (
            "height_scan_mismatches".to_owned(),
            Json::Int(height_scan_mismatches as i64),
        ),
        ("edits".to_owned(), edits_json),
        (
            "second_edit".to_owned(),
            match &second_edit_audit {
                Some((chunk, block)) => Json::Obj(vec![
                    ("chunk".to_owned(), json_str(chunk)),
                    ("block".to_owned(), json_str(block)),
                ]),
                None => Json::Null,
            },
        ),
        (
            "source_player_keys".to_owned(),
            json_str_list(&source_player_keys),
        ),
        (
            "written_player_keys".to_owned(),
            json_str_list(&written_player_keys),
        ),
        (
            "native_dropped_player_fields".to_owned(),
            json_str(&dropped_player_fields),
        ),
        ("source_entities".to_owned(), Json::Int(source_entities)),
        ("reload_entities".to_owned(), Json::Int(reload_entities)),
        ("source_tiles".to_owned(), Json::Int(source_tiles)),
        ("reload_tiles".to_owned(), Json::Int(reload_tiles)),
        ("reload_native".to_owned(), json_str("ok")),
    ]);
    Ok(CaseOutcome { row, audit })
}

fn sorted_keys(fields: &[(String, Tag)]) -> Vec<String> {
    let mut keys: Vec<String> = fields.iter().map(|(name, _)| name.clone()).collect();
    keys.sort();
    keys
}

fn data_long(level_bytes: &[u8], name: &'static str) -> Result<i64, String> {
    let root = read_level_root(level_bytes).map_err(|error| error.to_string())?;
    let fields = level_data_fields(&root).map_err(|error| error.to_string())?;
    match beta_core::save::compound_field(fields, name).map_err(|error| error.to_string())? {
        Tag::Long(value) => Ok(*value),
        _ => Err(format!("Data.{name} is not a Long")),
    }
}

#[allow(clippy::too_many_arguments)]
fn canonical_row(
    case_id: &str,
    point_dir: &Path,
    point: &str,
    source_last_played: i64,
    source_size_on_disk: i64,
    started_ms: i64,
    finished_ms: i64,
    first_alloc_delta: i64,
    source_level_sha: &str,
    first_level_sha: &str,
    point_old_status: &str,
    new_region: &str,
) -> Result<Vec<String>, String> {
    let level_bytes = read_regular(&point_dir.join("level.dat"))?;
    let root = read_level_root(&level_bytes).map_err(|error| error.to_string())?;
    let data = level_data_fields(&root).map_err(|error| error.to_string())?;
    let level_hash = level_known_sha256(data).map_err(|error| error.to_string())?;
    let player_hash = match data.iter().find(|(name, _)| name == "Player") {
        Some((_, tag @ Tag::Compound(_))) => {
            named_tag_sha256("Player", tag).map_err(|error| error.to_string())?
        }
        Some(_) => return Err(format!("{case_id}: written Player is not a compound")),
        None => "-".to_owned(),
    };
    let mut chunk_records: Vec<(i32, i32, Option<Vec<u8>>)> = Vec::new();
    for (cx, cz) in scene_chunks() {
        let path = point_dir.join(format!("region/r.{}.{}.mcr", cx >> 5, cz >> 5));
        let record = if path.is_file() {
            let bytes = read_regular(&path)?;
            let region = RegionFile::open(&bytes, RegionLimits::default())
                .map_err(|error| format!("region {cx},{cz}: {error}"))?;
            region
                .read_local((cx & 31) as u8, (cz & 31) as u8)
                .map_err(|error| format!("region {cx},{cz}: {error}"))?
                .map(|record| record.nbt)
        } else {
            None
        };
        chunk_records.push((cx, cz, record));
    }
    let chunk_projection = chunks_projection(
        chunk_records
            .iter()
            .map(|(cx, cz, record)| (*cx, *cz, record.as_deref())),
    )
    .map_err(|error| error.to_string())?;

    let mut region_files: Vec<(i32, i32, Option<Vec<u8>>)> = Vec::new();
    for (rx, rz) in [(-1, -1), (-1, 0), (0, -1), (0, 0)] {
        let path = point_dir.join(format!("region/r.{rx}.{rz}.mcr"));
        let bytes = if path.is_file() {
            Some(read_regular(&path)?)
        } else {
            None
        };
        region_files.push((rx, rz, bytes));
    }
    let region_projection = regions_projection(
        region_files
            .iter()
            .map(|(rx, rz, bytes)| (*rx, *rz, bytes.as_deref())),
        RegionLimits::default(),
    )
    .map_err(|error| error.to_string())?;

    let last_played = match data.iter().find(|(name, _)| name == "LastPlayed") {
        Some((_, Tag::Long(value))) => *value,
        _ => return Err(format!("{case_id}: Data.LastPlayed is not a Long")),
    };
    let size_on_disk = match data.iter().find(|(name, _)| name == "SizeOnDisk") {
        Some((_, Tag::Long(value))) => *value,
        _ => return Err(format!("{case_id}: Data.SizeOnDisk is not a Long")),
    };
    let last_played = last_played_status(last_played, source_last_played, started_ms, finished_ms);
    let size = size_on_disk_status(point, size_on_disk, source_size_on_disk, first_alloc_delta);
    let old = {
        let old_sha = read_optional_regular(&point_dir.join("level.dat_old"))?
            .map(|bytes| sha256_hex(&bytes));
        level_dat_old_status(old_sha.as_deref(), point, source_level_sha, first_level_sha)
    };
    if old != point_old_status {
        return Err(format!(
            "{case_id}: level.dat_old status {old} differs from the row {point_old_status}"
        ));
    }
    Ok(vec![
        case_id.to_owned(),
        level_hash,
        player_hash,
        chunk_projection.sha256,
        region_projection.sha256,
        last_played.to_owned(),
        size.to_owned(),
        old.to_owned(),
        new_region.to_owned(),
        "-".to_owned(),
        "ok".to_owned(),
    ])
}
