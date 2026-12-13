//! Strict SAVE-001-A01 core probe.
//!
//! Reads the frozen `tests/fixtures/save/live.tsv` corpus from stdin and, for
//! every case, applies the bounded edit/player change to the disposable
//! per-case world copy under `--work-root/case-<id>-rust/world` using only
//! `beta_core::save` / `region_edit` primitives. It reloads the written copy,
//! retains the re-serialized Level NBT and the first-save `level.dat`/region
//! files, performs the second bounded edit+save+reload continuation, and
//! prints one `tools/oracle/save_corpus.py` row per case
//! (`case_id, last_played, source_size_on_disk, written_size_on_disk,
//! allocation_delta, reload, chunk_nbt, first_level, first_region`).
//!
//! All rows are accumulated in memory: any late validation error leaves
//! stdout empty, reports on stderr and exits non-zero. The pristine input
//! copy is only read and is re-hashed at the end; it is never written.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::{Read, Write as _};
use std::path::{Path, PathBuf};

use beta_core::chunk::{BlockData, ChunkData};
use beta_core::height_map::apply_height_after_block_edit;
use beta_core::light::opacity_level;
use beta_core::nbt::{Limits, NamedTag, Tag};
use beta_core::region::{RegionFile, RegionLimits};
use beta_core::region_edit::{native_timestamp, replace_native};
use beta_core::save::{
    LevelMetadataUpdate, NativeChunkState, SupportedInventoryEntry, SupportedPlayerFields,
    compound_field, gzip_nbt, level_data_fields, native_chunk_nbt, read_level_root,
    size_on_disk_with_allocation, with_level_metadata, with_native_chunk_fields,
    with_supported_player_fields,
};
use beta_core::world::{LoadedChunk, load_chunk_nbt};

const INPUT_FILES: [&str; 5] = [
    "level.dat",
    "region/r.-1.-1.mcr",
    "region/r.-1.0.mcr",
    "region/r.0.-1.mcr",
    "region/r.0.0.mcr",
];
const INPUT_MARKER: &str = "SAVE-001 copied inputs\n";
const CASE_MARKER: &str = "SAVE-001 case copy\n";
const REGION_FILE: &str = "region/r.0.0.mcr";
const MAX_INPUT_BYTES: usize = 1 << 20;
const MAX_CASES: usize = 1000;
// The bounded C01 contract (docs/tasks/SAVE-001.md).
const TARGET: (i64, i64, i64, i64, i64, i64, i64) = (0, 0, 3, 10, 4, 1, 3);
const SECOND: (usize, usize, usize, u8, u8) = (4, 10, 4, 1, 3);

#[derive(Debug)]
struct Edit {
    x: usize,
    y: usize,
    z: usize,
    old_id: u8,
    new_id: u8,
}

#[derive(Debug)]
struct PlayerEdit {
    fields: SupportedPlayerFields,
}

#[derive(Debug)]
struct Case {
    id: String,
    edit: Option<Edit>,
    player: Option<PlayerEdit>,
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
            eprintln!("save_core_probe: {error}");
            std::process::exit(2);
        }
    }
}

#[derive(Debug)]
struct Config {
    pristine: PathBuf,
    work_root: PathBuf,
    retained: PathBuf,
    now_ms: i64,
}

fn parse_args(args: &[String]) -> Result<Config, String> {
    let mut pristine = None;
    let mut work_root = None;
    let mut retained = None;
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
            "--now-ms" => &mut now_ms,
            other => return Err(format!("unknown argument {other:?}")),
        };
        if slot.is_some() {
            return Err(format!("duplicate argument {flag}"));
        }
        *slot = Some(value.clone());
        index += 2;
    }
    let now_text = now_ms.ok_or("missing --now-ms")?;
    if !canonical_integer(&now_text) {
        return Err("--now-ms must be a canonical integer".to_owned());
    }
    let now_ms: i64 = now_text
        .parse()
        .map_err(|_| "--now-ms outside i64".to_owned())?;
    if now_ms < 0 {
        return Err("--now-ms must not be negative".to_owned());
    }
    Ok(Config {
        pristine: PathBuf::from(pristine.ok_or("missing --pristine")?),
        work_root: PathBuf::from(work_root.ok_or("missing --work-root")?),
        retained: PathBuf::from(retained.ok_or("missing --retained")?),
        now_ms,
    })
}

fn canonical_integer(text: &str) -> bool {
    // `-?(0|[1-9][0-9]*)`, matching the Java/Python corpus checkers.
    let digits = text.strip_prefix('-').unwrap_or(text);
    !digits.is_empty()
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && (digits.len() == 1 || !digits.starts_with('0'))
        && !(text.starts_with('-') && digits == "0")
}

fn parse_canonical(text: &str, what: &str, line: usize) -> Result<i64, String> {
    if !canonical_integer(text) {
        return Err(format!("line {line}: non-canonical integer for {what}"));
    }
    text.parse()
        .map_err(|_| format!("line {line}: {what} outside i64"))
}

fn canonical_decimal(text: &str, line: usize) -> Result<f64, String> {
    // `-?(0|[1-9][0-9]*)\.[0-9]+` as in SaveOracle.parseCorpus.
    let bad = || format!("line {line}: invalid position {text:?}");
    let body = text.strip_prefix('-').unwrap_or(text);
    let (whole, frac) = body.split_once('.').ok_or_else(bad)?;
    if whole.is_empty()
        || !whole.bytes().all(|byte| byte.is_ascii_digit())
        || (whole.len() > 1 && whole.starts_with('0'))
        || frac.is_empty()
        || !frac.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(bad());
    }
    let value: f64 = text.parse().map_err(|_| bad())?;
    if !value.is_finite() {
        return Err(format!("line {line}: non-finite position"));
    }
    Ok(value)
}

fn parse_corpus(raw: &[u8]) -> Result<Vec<Case>, String> {
    if raw.is_empty() {
        return Err("empty corpus".to_owned());
    }
    if raw.len() > MAX_INPUT_BYTES {
        return Err(format!("corpus exceeds {MAX_INPUT_BYTES} bytes"));
    }
    if raw.last() != Some(&b'\n') {
        return Err("corpus must end with LF".to_owned());
    }
    if raw.contains(&b'\r') {
        return Err("corpus must use LF line endings".to_owned());
    }
    let text = std::str::from_utf8(raw).map_err(|error| format!("corpus is not UTF-8: {error}"))?;
    let mut cases: Vec<Case> = Vec::new();
    let mut closed: BTreeSet<String> = BTreeSet::new();
    let mut current: Option<String> = None;
    for (index, line) in text.split_terminator('\n').enumerate() {
        let number = index + 1;
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 2
            || fields[0].is_empty()
            || !fields[0]
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
        {
            return Err(format!("line {number}: invalid case id"));
        }
        let id = fields[0];
        if current.as_deref() != Some(id) {
            if let Some(old) = &current {
                closed.insert(old.clone());
            }
            if closed.contains(id) {
                return Err(format!("line {number}: case rows are not contiguous"));
            }
            current = Some(id.to_owned());
        }
        let case = match cases.iter_mut().find(|case| case.id == id) {
            Some(case) => case,
            None => {
                cases.push(Case {
                    id: id.to_owned(),
                    edit: None,
                    player: None,
                });
                cases.last_mut().expect("just pushed")
            }
        };
        match fields[1] {
            "edit" => {
                if fields.len() != 9 || case.edit.is_some() {
                    return Err(format!("line {number}: invalid/duplicate edit row"));
                }
                let mut values = [0_i64; 7];
                for (slot, text) in values.iter_mut().zip(&fields[2..]) {
                    *slot = parse_canonical(text, "edit field", number)?;
                }
                let got = (
                    values[0], values[1], values[2], values[3], values[4], values[5], values[6],
                );
                if got != TARGET {
                    return Err(format!(
                        "line {number}: edit outside the bounded C01 contract"
                    ));
                }
                case.edit = Some(Edit {
                    x: values[2] as usize,
                    y: values[3] as usize,
                    z: values[4] as usize,
                    old_id: values[5] as u8,
                    new_id: values[6] as u8,
                });
            }
            "player" => {
                if fields.len() != 9 || case.player.is_some() {
                    return Err(format!("line {number}: invalid/duplicate player row"));
                }
                let pos = [
                    canonical_decimal(fields[2], number)?,
                    canonical_decimal(fields[3], number)?,
                    canonical_decimal(fields[4], number)?,
                ];
                let health = parse_canonical(fields[5], "health", number)?;
                let air = parse_canonical(fields[6], "air", number)?;
                let fire = parse_canonical(fields[7], "fire", number)?;
                if !(0..=32767).contains(&health)
                    || !(-32767..=32767).contains(&air)
                    || !(-32767..=32767).contains(&fire)
                {
                    return Err(format!("line {number}: player scalar outside i16"));
                }
                let mut inventory = Vec::new();
                let mut seen = [false; 36];
                if !fields[8].is_empty() {
                    for token in fields[8].split(';') {
                        let parts: Vec<&str> = token.split(':').collect();
                        if parts.len() != 4 {
                            return Err(format!("line {number}: invalid inventory token"));
                        }
                        let mut numbers = [0_i64; 4];
                        for (slot, text) in numbers.iter_mut().zip(&parts) {
                            if !canonical_integer(text) {
                                return Err(format!("line {number}: invalid inventory number"));
                            }
                            *slot = text
                                .parse()
                                .map_err(|_| format!("line {number}: invalid inventory number"))?;
                        }
                        let (slot, item_id, count, damage) =
                            (numbers[0], numbers[1], numbers[2], numbers[3]);
                        if !(0..=35).contains(&slot)
                            || !(0..=65535).contains(&item_id)
                            || !(1..=127).contains(&count)
                            || !(0..=255).contains(&damage)
                        {
                            return Err(format!("line {number}: inventory outside contract"));
                        }
                        if seen[slot as usize] {
                            return Err(format!("line {number}: duplicate inventory slot"));
                        }
                        seen[slot as usize] = true;
                        inventory.push(SupportedInventoryEntry {
                            slot: slot as i8,
                            id: item_id as u16,
                            count: count as i8,
                            damage: damage as i16,
                        });
                    }
                }
                case.player = Some(PlayerEdit {
                    fields: SupportedPlayerFields {
                        pos,
                        health: health as i16,
                        air: air as i16,
                        fire: fire as i16,
                        inventory,
                    },
                });
            }
            other => return Err(format!("line {number}: unknown kind {other:?}")),
        }
    }
    if cases.is_empty() || cases.len() > MAX_CASES {
        return Err("corpus case count outside contract".to_owned());
    }
    if !cases.iter().any(|case| case.edit.is_some())
        || !cases.iter().any(|case| case.player.is_some())
    {
        return Err("corpus must contain an edit case and a player case".to_owned());
    }
    Ok(cases)
}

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

fn write_regular(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if is_symlink(path) {
        return Err(format!("refusing to write symlink: {}", path.display()));
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .or_else(|_| {
            // Existing regular file in a disposable case copy: truncate it.
            std::fs::OpenOptions::new()
                .write(true)
                .truncate(true)
                .open(path)
        })
        .map_err(|error| format!("write {}: {error}", path.display()))?;
    file.write_all(bytes)
        .map_err(|error| format!("write {}: {error}", path.display()))
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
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

fn canonical_dir(path: &Path) -> Result<PathBuf, String> {
    let resolved =
        std::fs::canonicalize(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if !resolved.is_dir() {
        return Err(format!("{} is not a directory", path.display()));
    }
    Ok(resolved)
}

fn data_long(root: &NamedTag, name: &'static str) -> Result<i64, String> {
    let fields = level_data_fields(root).map_err(|error| error.to_string())?;
    match compound_field(fields, name).map_err(|error| error.to_string())? {
        Tag::Long(value) => Ok(*value),
        _ => Err(format!("Data.{name} is not a Long")),
    }
}

fn player_fields(root: &NamedTag) -> Result<&[(String, Tag)], String> {
    let fields = level_data_fields(root).map_err(|error| error.to_string())?;
    let index = fields
        .iter()
        .position(|(key, _)| key == "Player")
        .ok_or("Data.Player is absent")?;
    match &fields[index].1 {
        Tag::Compound(player) => Ok(player),
        _ => Err("Data.Player is not a compound".to_owned()),
    }
}

#[derive(Debug, Clone, PartialEq)]
struct ObservedPlayer {
    pos_bits: [u64; 3],
    health: i16,
    air: i16,
    fire: i16,
    inventory: Vec<(i8, i16, i8, i16)>,
}

fn observe_player(root: &NamedTag) -> Result<ObservedPlayer, String> {
    let fields = player_fields(root)?;
    let get_short = |name: &'static str| -> Result<i16, String> {
        match compound_field(fields, name).map_err(|error| error.to_string())? {
            Tag::Short(value) => Ok(*value),
            _ => Err(format!("Player.{name} is not a Short")),
        }
    };
    let pos_bits = match compound_field(fields, "Pos").map_err(|error| error.to_string())? {
        Tag::List {
            element_type: beta_core::nbt::TagType::Double,
            values,
        } if values.len() == 3 => {
            let mut bits = [0_u64; 3];
            for (slot, tag) in bits.iter_mut().zip(values.iter()) {
                match tag {
                    Tag::Double(value) => *slot = value.to_bits(),
                    _ => return Err("Player.Pos entries are not Double".to_owned()),
                }
            }
            bits
        }
        _ => return Err("Player.Pos is not three doubles".to_owned()),
    };
    let Tag::List { values, .. } =
        compound_field(fields, "Inventory").map_err(|error| error.to_string())?
    else {
        return Err("Player.Inventory is not a list".to_owned());
    };
    let mut inventory = Vec::new();
    for entry in values {
        let Tag::Compound(entry_fields) = entry else {
            return Err("Player.Inventory entry is not a compound".to_owned());
        };
        let slot = match compound_field(entry_fields, "Slot").map_err(|error| error.to_string())? {
            Tag::Byte(value) => *value,
            _ => return Err("inventory Slot is not a Byte".to_owned()),
        };
        if !(0..36).contains(&slot) {
            continue;
        }
        let short = |name: &'static str| -> Result<i16, String> {
            match compound_field(entry_fields, name).map_err(|error| error.to_string())? {
                Tag::Short(value) => Ok(*value),
                _ => Err(format!("inventory {name} is not a Short")),
            }
        };
        let count =
            match compound_field(entry_fields, "Count").map_err(|error| error.to_string())? {
                Tag::Byte(value) => *value,
                _ => return Err("inventory Count is not a Byte".to_owned()),
            };
        inventory.push((slot, short("id")?, count, short("Damage")?));
    }
    inventory.sort();
    Ok(ObservedPlayer {
        pos_bits,
        health: get_short("Health")?,
        air: get_short("Air")?,
        fire: get_short("Fire")?,
        inventory,
    })
}

fn expected_observed(fields: &SupportedPlayerFields) -> ObservedPlayer {
    let mut inventory: Vec<(i8, i16, i8, i16)> = fields
        .inventory
        .iter()
        .map(|entry| (entry.slot, entry.id as i16, entry.count, entry.damage))
        .collect();
    inventory.sort();
    ObservedPlayer {
        pos_bits: fields.pos.map(|value| value.to_bits()),
        health: fields.health,
        air: fields.air,
        fire: fields.fire,
        inventory,
    }
}

fn load_target(region_bytes: &[u8]) -> Result<LoadedChunk, String> {
    let region = RegionFile::open(region_bytes, RegionLimits::default())
        .map_err(|error| format!("region: {error}"))?;
    let record = region
        .read_local(0, 0)
        .map_err(|error| format!("region: {error}"))?
        .ok_or("target chunk (0,0) is absent")?;
    load_chunk_nbt(record.nbt, (0, 0), Limits::default()).map_err(|error| error.to_string())
}

fn opacity_table() -> [u8; 256] {
    let mut table = [0_u8; 256];
    for (index, slot) in table.iter_mut().enumerate() {
        *slot = opacity_level(index as u8);
    }
    table
}

fn apply_edit(
    loaded: &LoadedChunk,
    x: usize,
    y: usize,
    z: usize,
    old_id: u8,
    new_id: u8,
) -> Result<(ChunkData, [u8; 256]), String> {
    let block = loaded
        .data
        .get(x as u8, y as u8, z as u8)
        .map_err(|error| error.to_string())?;
    if block.id != old_id {
        return Err(format!(
            "source block at ({x},{y},{z}) is {} expected {old_id}",
            block.id
        ));
    }
    let mut data = loaded.data.clone();
    data.set(
        x as u8,
        y as u8,
        z as u8,
        BlockData {
            id: new_id,
            ..block
        },
    )
    .map_err(|error| error.to_string())?;
    let mut height_map = loaded.height_map;
    apply_height_after_block_edit(
        &mut height_map,
        data.raw_arrays().0,
        x,
        y,
        z,
        new_id,
        &opacity_table(),
    )
    .map_err(|error| error.to_string())?;
    Ok((data, height_map))
}

fn preserved_chunk_nbt(
    loaded: &LoadedChunk,
    data: &ChunkData,
    height_map: &[u8; 256],
    last_update: i64,
) -> Result<Vec<u8>, String> {
    let state = NativeChunkState {
        x: loaded.x,
        z: loaded.z,
        last_update,
        terrain_populated: loaded.terrain_populated,
        data,
        height_map,
        entities: &loaded.entities,
        tile_entities: &loaded.tile_entities,
    };
    let root = with_native_chunk_fields(&loaded.root, &state).map_err(|error| error.to_string())?;
    beta_core::nbt::write_named(&root, Limits::default()).map_err(|error| error.to_string())
}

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
    let marker = read_regular(&pristine.join(".save-input-copy"))?;
    if marker != INPUT_MARKER.as_bytes() {
        return Err("pristine input copy marker is missing or invalid".to_owned());
    }
    let mut pristine_hashes = Vec::new();
    for name in INPUT_FILES {
        pristine_hashes.push(beta_core::save::sha256_hex(&read_regular(
            &pristine.join(name),
        )?));
    }

    let mut rows = String::new();
    for case in &cases {
        let row = run_case(config, case, &work_root, &retained)?;
        writeln!(rows, "{row}").map_err(|error| error.to_string())?;
    }

    for (name, before) in INPUT_FILES.iter().zip(&pristine_hashes) {
        let after = beta_core::save::sha256_hex(&read_regular(&pristine.join(name))?);
        if &after != before {
            return Err(format!("pristine input changed during run: {name}"));
        }
    }
    Ok(rows)
}

fn run_case(
    config: &Config,
    case: &Case,
    work_root: &Path,
    retained: &Path,
) -> Result<String, String> {
    let case_root = work_root.join(format!("case-{}-rust", case.id));
    let world = case_root.join("world");
    if is_symlink(&world) || !world.is_dir() {
        return Err(format!("{}: case world copy is missing", case.id));
    }
    let marker = read_regular(&world.join(".save-case-copy"))?;
    if marker != CASE_MARKER.as_bytes() {
        return Err(format!(
            "{}: case copy marker is missing or invalid",
            case.id
        ));
    }
    let level_path = world.join("level.dat");
    let region_path = world.join(REGION_FILE);
    let source_level_bytes = read_regular(&level_path)?;
    let source_region_bytes = read_regular(&region_path)?;
    let source_root = read_level_root(&source_level_bytes).map_err(|error| error.to_string())?;
    let _source_last_played = data_long(&source_root, "LastPlayed")?;
    let source_size_on_disk = data_long(&source_root, "SizeOnDisk")?;
    let time = data_long(&source_root, "Time")?;
    let loaded = load_target(&source_region_bytes)?;
    if !loaded.entities.is_empty() || !loaded.tile_entities.is_empty() {
        return Err(format!(
            "{}: target chunk entities/tile entities are not empty",
            case.id
        ));
    }

    let mut region_bytes = source_region_bytes.clone();
    let mut allocation_delta: u64 = 0;

    if let Some(edit) = &case.edit {
        let (data, height_map) =
            apply_edit(&loaded, edit.x, edit.y, edit.z, edit.old_id, edit.new_id)?;
        let nbt = preserved_chunk_nbt(&loaded, &data, &height_map, time)?;
        let written = replace_native(
            &region_bytes,
            0,
            0,
            &nbt,
            native_timestamp(config.now_ms),
            RegionLimits::default(),
        )
        .map_err(|error| error.to_string())?;
        allocation_delta = written.allocation_delta_bytes;
        region_bytes = written.bytes;
        write_regular(&region_path, &region_bytes)?;
    }

    if let Some(player) = &case.player {
        let mut working_root = with_supported_player_fields(&source_root, &player.fields)
            .map_err(|error| error.to_string())?;
        let size_on_disk = size_on_disk_with_allocation(source_size_on_disk, allocation_delta)
            .map_err(|error| error.to_string())?;
        working_root = with_level_metadata(
            &working_root,
            &LevelMetadataUpdate {
                last_played: Some(config.now_ms),
                size_on_disk: Some(size_on_disk),
                version: Some(beta_core::save::NATIVE_LEVEL_VERSION),
            },
        )
        .map_err(|error| error.to_string())?;
        let level_bytes = gzip_nbt(&working_root).map_err(|error| error.to_string())?;
        // Native fm.a rotates level.dat -> level.dat_old before publishing.
        write_regular(&world.join("level.dat_old"), &source_level_bytes)?;
        write_regular(&level_path, &level_bytes)?;
    }

    // First reload through the Rust read path, mirroring the native verify.
    let reloaded_root =
        read_level_root(&read_regular(&level_path)?).map_err(|error| error.to_string())?;
    let written_last_played = data_long(&reloaded_root, "LastPlayed")?;
    let written_size_on_disk = data_long(&reloaded_root, "SizeOnDisk")?;
    let reloaded_time = data_long(&reloaded_root, "Time")?;
    if let Some(player) = &case.player {
        let observed = observe_player(&reloaded_root)?;
        if observed != expected_observed(&player.fields) {
            return Err(format!(
                "{}: reloaded player differs after first save",
                case.id
            ));
        }
    }
    let reloaded_chunk = load_target(&read_regular(&region_path)?)?;
    if let Some(edit) = &case.edit {
        let block = reloaded_chunk
            .data
            .get(edit.x as u8, edit.y as u8, edit.z as u8)
            .map_err(|error| error.to_string())?;
        if block.id != edit.new_id {
            return Err(format!("{}: first edit missing after reload", case.id));
        }
    }
    let retained_state = NativeChunkState::from_loaded(&reloaded_chunk, reloaded_time);
    let retained_bytes = native_chunk_nbt(&retained_state).map_err(|error| error.to_string())?;
    let retained_path = retained.join(format!("{}-chunk-level.nbt", case.id));
    write_new(&retained_path, &retained_bytes)?;

    let first_save = case_root.join("first-save");
    std::fs::create_dir(&first_save).map_err(|error| format!("create first-save: {error}"))?;
    let first_level = first_save.join("level.dat");
    let first_region = first_save.join("r.0.0.mcr");
    write_new(&first_level, &read_regular(&level_path)?)?;
    write_new(&first_region, &read_regular(&region_path)?)?;

    // Second bounded continuation: block (4,10,4) 1 -> 3 when still stone,
    // and Health 17 -> 18 for a player case, then save+reload again.
    let mut second_applied = false;
    let mut second_allocation_delta: u64 = 0;
    {
        let block = reloaded_chunk
            .data
            .get(SECOND.0 as u8, SECOND.1 as u8, SECOND.2 as u8)
            .map_err(|error| error.to_string())?;
        if block.id == SECOND.3 {
            let (data, height_map) = apply_edit(
                &reloaded_chunk,
                SECOND.0,
                SECOND.1,
                SECOND.2,
                SECOND.3,
                SECOND.4,
            )?;
            let nbt = preserved_chunk_nbt(&reloaded_chunk, &data, &height_map, reloaded_time)?;
            let current_region = read_regular(&region_path)?;
            let written = replace_native(
                &current_region,
                0,
                0,
                &nbt,
                native_timestamp(config.now_ms),
                RegionLimits::default(),
            )
            .map_err(|error| error.to_string())?;
            second_allocation_delta = written.allocation_delta_bytes;
            write_regular(&region_path, &written.bytes)?;
            second_applied = true;
        }
    }
    if case.player.is_some() {
        let fields = {
            let observed = observe_player(&reloaded_root)?;
            SupportedPlayerFields {
                pos: observed.pos_bits.map(f64::from_bits),
                health: 18,
                air: observed.air,
                fire: observed.fire,
                inventory: observed
                    .inventory
                    .iter()
                    .map(|(slot, id, count, damage)| SupportedInventoryEntry {
                        slot: *slot,
                        id: *id as u16,
                        count: *count,
                        damage: *damage,
                    })
                    .collect(),
            }
        };
        let base = with_supported_player_fields(&reloaded_root, &fields)
            .map_err(|error| error.to_string())?;
        // Native policy for the second save: current SizeOnDisk plus its
        // allocation delta (not part of the first-save canonical row).
        let second_size =
            size_on_disk_with_allocation(written_size_on_disk, second_allocation_delta)
                .map_err(|error| error.to_string())?;
        let updated = with_level_metadata(
            &base,
            &LevelMetadataUpdate {
                last_played: Some(config.now_ms),
                size_on_disk: Some(second_size),
                version: Some(beta_core::save::NATIVE_LEVEL_VERSION),
            },
        )
        .map_err(|error| error.to_string())?;
        write_regular(
            &level_path,
            &gzip_nbt(&updated).map_err(|error| error.to_string())?,
        )?;
    }

    let final_root =
        read_level_root(&read_regular(&level_path)?).map_err(|error| error.to_string())?;
    if case.player.is_some() && observe_player(&final_root)?.health != 18 {
        return Err(format!(
            "{}: second player edit missing after reload",
            case.id
        ));
    }
    let final_chunk = load_target(&read_regular(&region_path)?)?;
    if let Some(edit) = &case.edit {
        let block = final_chunk
            .data
            .get(edit.x as u8, edit.y as u8, edit.z as u8)
            .map_err(|error| error.to_string())?;
        if block.id != edit.new_id {
            return Err(format!("{}: first edit lost after second save", case.id));
        }
    }
    if second_applied {
        let block = final_chunk
            .data
            .get(SECOND.0 as u8, SECOND.1 as u8, SECOND.2 as u8)
            .map_err(|error| error.to_string())?;
        if block.id != SECOND.4 {
            return Err(format!("{}: second edit missing after reload", case.id));
        }
    }

    let allocation_delta_row = written_size_on_disk
        .checked_sub(source_size_on_disk)
        .ok_or_else(|| format!("{}: written SizeOnDisk regressed", case.id))?;
    let abs = |path: &Path| -> Result<String, String> {
        Ok(std::fs::canonicalize(path)
            .map_err(|error| error.to_string())?
            .to_string_lossy()
            .into_owned())
    };
    Ok(format!(
        "{}\t{}\t{}\t{}\t{}\tok\t{}\t{}\t{}",
        case.id,
        written_last_played,
        source_size_on_disk,
        written_size_on_disk,
        allocation_delta_row,
        abs(&retained_path)?,
        abs(&first_level)?,
        abs(&first_region)?
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FROZEN: &str = "# edit:   case_id        kind    chunk_x chunk_z x  y   z  old_id new_id\nsave-block-01\tedit\t0\t0\t3\t10\t4\t1\t3\n# player: case_id        kind    pos_x pos_y              pos_z health air fire inventory(slot:id:count:damage;...)\nsave-player-01\tplayer\t-9.0\t66.62000000476837\t-5.0\t17\t321\t-80\t0:1:5:0;35:17:2:3\n# both\nsave-both-01\tedit\t0\t0\t3\t10\t4\t1\t3\nsave-both-01\tplayer\t-9.0\t66.62000000476837\t-5.0\t17\t321\t-80\t0:1:5:0;35:17:2:3\n";

    #[test]
    fn frozen_corpus_parses_to_three_cases() {
        let cases = parse_corpus(FROZEN.as_bytes()).unwrap();
        assert_eq!(cases.len(), 3);
        assert!(cases[0].edit.is_some() && cases[0].player.is_none());
        assert!(cases[1].edit.is_none() && cases[1].player.is_some());
        assert!(cases[2].edit.is_some() && cases[2].player.is_some());
        let player = cases[1].player.as_ref().unwrap();
        assert_eq!(player.fields.pos[1].to_bits(), 0x4050_a7ae_1480_0000);
        assert_eq!(player.fields.inventory.len(), 2);
        assert_eq!(player.fields.inventory[1].slot, 35);
    }

    #[test]
    fn late_corpus_error_rejects_whole_input() {
        // A valid prefix followed by a bad row must not yield cases.
        let bad = format!("{FROZEN}save-block-01\tedit\t0\t0\t3\t10\t4\t1\t3\n");
        assert!(parse_corpus(bad.as_bytes()).is_err());
        let out_of_contract = FROZEN.replace(
            "save-block-01\tedit\t0\t0\t3\t10\t4\t1\t3",
            "save-block-01\tedit\t0\t0\t3\t10\t4\t1\t4",
        );
        assert!(parse_corpus(out_of_contract.as_bytes()).is_err());
        let no_final_lf = FROZEN.trim_end_matches('\n');
        assert!(parse_corpus(no_final_lf.as_bytes()).is_err());
        let duplicate_slot = FROZEN.replace("0:1:5:0;35:17:2:3", "0:1:5:0;0:1:5:0");
        assert!(parse_corpus(duplicate_slot.as_bytes()).is_err());
    }

    #[test]
    fn args_are_strict() {
        let ok = parse_args(&[
            "--pristine".into(),
            "p".into(),
            "--work-root".into(),
            "w".into(),
            "--retained".into(),
            "r".into(),
            "--now-ms".into(),
            "1800000000000".into(),
        ])
        .unwrap();
        assert_eq!(ok.now_ms, 1_800_000_000_000);
        assert!(parse_args(&["--pristine".into(), "p".into()]).is_err());
        assert!(
            parse_args(&[
                "--pristine".into(),
                "p".into(),
                "--work-root".into(),
                "w".into(),
                "--retained".into(),
                "r".into(),
                "--now-ms".into(),
                "-1".into(),
            ])
            .is_err()
        );
    }
}
