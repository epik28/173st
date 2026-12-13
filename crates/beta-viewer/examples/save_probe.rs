//! Strict SAVE-001-A02 viewer probe.
//!
//! Reads the frozen `tests/fixtures/save/live.tsv` corpus from stdin and,
//! for every case, runs the bounded session save through the viewer save
//! path (`save_transaction::prepare_native` + `save_publish::publish_copy`,
//! i.e. beta-core native primitives with staged fsync/NOREPLACE publish) on
//! the disposable per-case world copy under `--work-root/case-<id>-rust/`.
//! It reloads the published copy through the Rust loaders, retains the first
//! published `level.dat`/region and the re-serialized Level NBT, then applies
//! the second bounded edit (block (4,10,4) 1 -> 3 when still stone, Health
//! 17 -> 18 for player cases), publishes again and reloads once more. One
//! `tools/oracle/save_corpus.py` row per case is printed:
//! `case_id, last_played, source_size_on_disk, written_size_on_disk,
//! allocation_delta, reload, chunk_nbt, first_level, first_region`.
//!
//! All rows are accumulated in memory: any late error leaves stdout empty,
//! reports on stderr and exits non-zero. The pristine input copy and each
//! case source copy are only read (publishing snapshots them); the pristine
//! copy is re-hashed at the end.

#[cfg(target_os = "linux")]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(output) => {
            use std::io::Write as _;
            let stdout = std::io::stdout();
            let mut handle = stdout.lock();
            if handle.write_all(output.as_bytes()).is_err() {
                std::process::exit(1);
            }
        }
        Err(error) => {
            eprintln!("save_probe: {error}");
            std::process::exit(2);
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("save_probe: staged publish is supported on Linux only");
    std::process::exit(2);
}

#[cfg(target_os = "linux")]
mod imp {
    use std::collections::{BTreeMap, BTreeSet};
    use std::ffi::OsStr;
    use std::fmt::Write as _;
    use std::io::{Read, Write as _};
    use std::path::{Path, PathBuf};

    use beta_core::{
        items::{Inventory, ItemStack},
        nbt::{Limits, NamedTag, Tag, TagType},
        region::{RegionFile, RegionLimits},
        region_edit::native_timestamp,
        save::{
            NativeChunkState, compound_field, level_data_fields, native_chunk_nbt, read_level_root,
            sha256_hex,
        },
        world::{LoadedChunk, load_chunk_nbt},
    };
    use beta_viewer::{
        player_inventory_save::PlayerSaveState,
        save_compositor::BlockIdEdit,
        save_publish::{SaveBaseline, publish_copy},
        save_transaction::{
            NativeChunkChange, NativeRegionChanges, NativeSaveMetadata, PreparedNativeSave,
            prepare_native,
        },
    };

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
        x: u8,
        y: u8,
        z: u8,
        old_id: u8,
        new_id: u8,
    }

    #[derive(Debug, Clone, Copy)]
    struct RawEntry {
        slot: usize,
        id: u16,
        count: u8,
        damage: u16,
    }

    #[derive(Debug)]
    struct PlayerEdit {
        pos: [f64; 3],
        health: i16,
        air: i16,
        fire: i16,
        inventory: Vec<RawEntry>,
    }

    #[derive(Debug)]
    struct Case {
        id: String,
        edit: Option<Edit>,
        player: Option<PlayerEdit>,
    }

    #[derive(Debug)]
    pub struct Config {
        pristine: PathBuf,
        work_root: PathBuf,
        retained: PathBuf,
        now_ms: i64,
    }

    pub fn run(args: &[String]) -> Result<String, String> {
        let config = parse_args(args)?;
        let mut raw = Vec::new();
        std::io::stdin()
            .take((MAX_INPUT_BYTES + 1) as u64)
            .read_to_end(&mut raw)
            .map_err(|_| "stdin: read failed".to_owned())?;
        execute(&config, &raw)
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
        let text =
            std::str::from_utf8(raw).map_err(|error| format!("corpus is not UTF-8: {error}"))?;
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
                        x: values[2] as u8,
                        y: values[3] as u8,
                        z: values[4] as u8,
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
                                *slot = text.parse().map_err(|_| {
                                    format!("line {number}: invalid inventory number")
                                })?;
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
                            inventory.push(RawEntry {
                                slot: slot as usize,
                                id: item_id as u16,
                                count: count as u8,
                                damage: damage as u16,
                            });
                        }
                    }
                    case.player = Some(PlayerEdit {
                        pos,
                        health: health as i16,
                        air: air as i16,
                        fire: fire as i16,
                        inventory,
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
        let mut found = None;
        for (index, (key, _)) in fields.iter().enumerate() {
            if key == "Player" {
                if found.is_some() {
                    return Err("Data.Player is duplicated".to_owned());
                }
                found = Some(index);
            }
        }
        let index = found.ok_or("Data.Player is absent")?;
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
                element_type: TagType::Double,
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
            let slot =
                match compound_field(entry_fields, "Slot").map_err(|error| error.to_string())? {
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

    fn state_to_observed(state: &PlayerSaveState) -> Result<ObservedPlayer, String> {
        let mut inventory = Vec::new();
        for slot in 0..36 {
            let stack = state
                .inventory
                .stack_at(slot)
                .map_err(|error| error.to_string())?;
            if let Some(stack) = stack {
                inventory.push((
                    slot as i8,
                    stack.id() as i16,
                    stack.count() as i8,
                    stack.signed_damage() as i16,
                ));
            }
        }
        inventory.sort();
        Ok(ObservedPlayer {
            pos_bits: state.position.map(|value| value.to_bits()),
            health: state.health,
            air: state.air,
            fire: state.fire,
            inventory,
        })
    }

    fn observed_to_state(
        observed: &ObservedPlayer,
        health: i16,
    ) -> Result<PlayerSaveState, String> {
        let mut inventory = Inventory::new();
        for &(slot, id, count, damage) in &observed.inventory {
            let stack = ItemStack::new(
                u16::try_from(id).map_err(|_| "inventory id outside u16".to_owned())?,
                u8::try_from(count).map_err(|_| "inventory count outside u8".to_owned())?,
                u16::try_from(damage).map_err(|_| "inventory damage outside u16".to_owned())?,
            )
            .map_err(|error| error.to_string())?;
            inventory
                .set_slot(slot as usize, Some(stack))
                .map_err(|error| error.to_string())?;
        }
        Ok(PlayerSaveState {
            position: observed.pos_bits.map(f64::from_bits),
            health,
            air: observed.air,
            fire: observed.fire,
            inventory,
        })
    }

    fn corpus_to_state(player: &PlayerEdit) -> Result<PlayerSaveState, String> {
        let mut inventory = Inventory::new();
        for entry in &player.inventory {
            let stack = ItemStack::new(entry.id, entry.count, entry.damage)
                .map_err(|error| error.to_string())?;
            inventory
                .set_slot(entry.slot, Some(stack))
                .map_err(|error| error.to_string())?;
        }
        // Corpus Pos is already the exact saved eye point.
        Ok(PlayerSaveState {
            position: player.pos,
            health: player.health,
            air: player.air,
            fire: player.fire,
            inventory,
        })
    }

    struct LoadedWorld {
        level_bytes: Vec<u8>,
        region_bytes: Vec<u8>,
        root: NamedTag,
        time: i64,
        source_size_on_disk: i64,
        loaded: LoadedChunk,
    }

    fn load_world_files(dir: &Path, what: &str) -> Result<LoadedWorld, String> {
        let level_bytes = read_regular(&dir.join("level.dat"))?;
        let region_bytes = read_regular(&dir.join(REGION_FILE))?;
        let root = read_level_root(&level_bytes).map_err(|error| error.to_string())?;
        let time = data_long(&root, "Time")?;
        let source_size_on_disk = data_long(&root, "SizeOnDisk")?;
        let region = RegionFile::open(&region_bytes, RegionLimits::default())
            .map_err(|error| format!("{what} region: {error}"))?;
        let record = region
            .read_local(0, 0)
            .map_err(|error| format!("{what} region: {error}"))?
            .ok_or_else(|| format!("{what}: target chunk (0,0) is absent"))?;
        let loaded = load_chunk_nbt(record.nbt, (0, 0), Limits::default())
            .map_err(|error| error.to_string())?;
        if !loaded.entities.is_empty() || !loaded.tile_entities.is_empty() {
            return Err(format!(
                "{what}: target chunk entities/tile entities are not empty"
            ));
        }
        Ok(LoadedWorld {
            level_bytes,
            region_bytes,
            root,
            time,
            source_size_on_disk,
            loaded,
        })
    }

    fn publish(
        source_world: &Path,
        private_parent: &Path,
        stage: &str,
        destination: &str,
        baseline_level: &[u8],
        baseline_region: Option<&[u8]>,
        prepared: &PreparedNativeSave,
    ) -> Result<PathBuf, String> {
        let mut baseline_regions: BTreeMap<(i32, i32), &[u8]> = BTreeMap::new();
        if let Some(region) = baseline_region {
            baseline_regions.insert((0, 0), region);
        }
        publish_copy(
            source_world,
            private_parent,
            OsStr::new(stage),
            OsStr::new(destination),
            &SaveBaseline {
                level_gzip: baseline_level,
                regions: baseline_regions,
            },
            &prepared.candidate,
        )
        .map_err(|error| error.to_string())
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
            pristine_hashes.push(sha256_hex(&read_regular(&pristine.join(name))?));
        }

        let mut rows = String::new();
        for case in &cases {
            let row = run_case(config, case, &work_root, &retained, &pristine_hashes)?;
            writeln!(rows, "{row}").map_err(|error| error.to_string())?;
        }

        for (name, before) in INPUT_FILES.iter().zip(&pristine_hashes) {
            let after = sha256_hex(&read_regular(&pristine.join(name))?);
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
        pristine_hashes: &[String],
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
        for (name, expected) in INPUT_FILES.iter().zip(pristine_hashes) {
            let actual = sha256_hex(&read_regular(&world.join(name))?);
            if &actual != expected {
                return Err(format!(
                    "{}: case copy {name} differs from the pristine input",
                    case.id
                ));
            }
        }
        let source = load_world_files(&world, &case.id)?;
        let timestamp = native_timestamp(config.now_ms);

        // First bounded save through the viewer transaction + staged publish.
        let first_edits: Vec<BlockIdEdit> = case
            .edit
            .as_ref()
            .map(|edit| BlockIdEdit {
                x: edit.x,
                y: edit.y,
                z: edit.z,
                old_id: edit.old_id,
                new_id: edit.new_id,
            })
            .into_iter()
            .collect();
        let first_player = case.player.as_ref().map(corpus_to_state).transpose()?;
        let first_change = NativeChunkChange {
            coords: (0, 0),
            source_nbt: &source.loaded.raw_nbt,
            loaded: &source.loaded,
            edits: &first_edits,
            timestamp,
        };
        let first_batches = if case.edit.is_some() {
            vec![NativeRegionChanges {
                region_coords: (0, 0),
                source: &source.region_bytes,
                chunks: std::slice::from_ref(&first_change),
            }]
        } else {
            Vec::new()
        };
        let first_metadata = first_player.as_ref().map(|_| NativeSaveMetadata {
            now_ms: config.now_ms,
            source_size_on_disk: source.source_size_on_disk,
        });
        let prepared = prepare_native(
            &source.root,
            first_player.as_ref(),
            &first_batches,
            first_metadata,
        )
        .map_err(|error| error.to_string())?;
        let published1 = publish(
            &world,
            &case_root,
            ".stage-1",
            "published-1",
            &source.level_bytes,
            if case.edit.is_some() {
                Some(&source.region_bytes)
            } else {
                None
            },
            &prepared,
        )?;

        // Reload the published copy through the Rust read path.
        let reloaded = load_world_files(&published1, &case.id)?;
        let written_last_played = data_long(&reloaded.root, "LastPlayed")?;
        let written_size_on_disk = data_long(&reloaded.root, "SizeOnDisk")?;
        if let (Some(player), Some(state)) = (&case.player, &first_player) {
            let observed = observe_player(&reloaded.root)?;
            if observed != state_to_observed(state)? {
                return Err(format!(
                    "{}: reloaded player differs after first save",
                    case.id
                ));
            }
            let _ = player;
        }
        if let Some(edit) = &case.edit {
            let block = reloaded
                .loaded
                .data
                .get(edit.x, edit.y, edit.z)
                .map_err(|error| error.to_string())?;
            if block.id != edit.new_id {
                return Err(format!("{}: first edit missing after reload", case.id));
            }
        }
        let retained_state = NativeChunkState::from_loaded(&reloaded.loaded, reloaded.time);
        let retained_bytes =
            native_chunk_nbt(&retained_state).map_err(|error| error.to_string())?;
        let retained_path = retained.join(format!("{}-chunk-level.nbt", case.id));
        write_new(&retained_path, &retained_bytes)?;
        let first_level = published1.join("level.dat");
        let first_region = published1.join(REGION_FILE);
        if !first_level.is_file() || !first_region.is_file() {
            return Err(format!("{}: published first save is incomplete", case.id));
        }

        // Second bounded continuation: block (4,10,4) 1 -> 3 when still stone,
        // and Health -> 18 for a player case, then publish + reload again.
        // The first published copy is the (read-only) source of this publish,
        // so the retained first-save files stay untouched.
        let second_block = reloaded
            .loaded
            .data
            .get(SECOND.0 as u8, SECOND.1 as u8, SECOND.2 as u8)
            .map_err(|error| error.to_string())?;
        let second_applied = second_block.id == SECOND.3;
        let second_edits: Vec<BlockIdEdit> = if second_applied {
            vec![BlockIdEdit {
                x: SECOND.0 as u8,
                y: SECOND.1 as u8,
                z: SECOND.2 as u8,
                old_id: SECOND.3,
                new_id: SECOND.4,
            }]
        } else {
            Vec::new()
        };
        let second_player = if case.player.is_some() {
            let observed = observe_player(&reloaded.root)?;
            Some(observed_to_state(&observed, 18)?)
        } else {
            None
        };
        let second_change = NativeChunkChange {
            coords: (0, 0),
            source_nbt: &reloaded.loaded.raw_nbt,
            loaded: &reloaded.loaded,
            edits: &second_edits,
            timestamp,
        };
        let second_batches = if second_applied {
            vec![NativeRegionChanges {
                region_coords: (0, 0),
                source: &reloaded.region_bytes,
                chunks: std::slice::from_ref(&second_change),
            }]
        } else {
            Vec::new()
        };
        let second_metadata = second_player.as_ref().map(|_| NativeSaveMetadata {
            now_ms: config.now_ms,
            source_size_on_disk: written_size_on_disk,
        });
        let prepared2 = prepare_native(
            &reloaded.root,
            second_player.as_ref(),
            &second_batches,
            second_metadata,
        )
        .map_err(|error| error.to_string())?;
        let published2 = publish(
            &published1,
            &case_root,
            ".stage-2",
            "published-2",
            &reloaded.level_bytes,
            if second_applied {
                Some(&reloaded.region_bytes)
            } else {
                None
            },
            &prepared2,
        )?;

        let final_world = load_world_files(&published2, &case.id)?;
        if case.player.is_some() && observe_player(&final_world.root)?.health != 18 {
            return Err(format!(
                "{}: second player edit missing after reload",
                case.id
            ));
        }
        if let Some(edit) = &case.edit {
            let block = final_world
                .loaded
                .data
                .get(edit.x, edit.y, edit.z)
                .map_err(|error| error.to_string())?;
            if block.id != edit.new_id {
                return Err(format!("{}: first edit lost after second save", case.id));
            }
        }
        if second_applied {
            let block = final_world
                .loaded
                .data
                .get(SECOND.0 as u8, SECOND.1 as u8, SECOND.2 as u8)
                .map_err(|error| error.to_string())?;
            if block.id != SECOND.4 {
                return Err(format!("{}: second edit missing after reload", case.id));
            }
        }

        let allocation_delta_row = written_size_on_disk
            .checked_sub(source.source_size_on_disk)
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
            source.source_size_on_disk,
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
            assert_eq!(player.pos[1].to_bits(), 0x4050_a7ae_1480_0000);
            assert_eq!(player.inventory.len(), 2);
            assert_eq!(player.inventory[1].slot, 35);
            let state = corpus_to_state(player).unwrap();
            assert_eq!(state_to_observed(&state).unwrap().health, 17);
        }

        #[test]
        fn late_corpus_error_rejects_whole_input() {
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
}

#[cfg(target_os = "linux")]
use imp::run;
