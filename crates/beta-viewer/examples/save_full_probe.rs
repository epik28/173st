//! Strict SAVE-002-A02 viewer probe.
//!
//! Reads the frozen `tests/fixtures/save-full/full.tsv` corpus from stdin
//! and, for every case, runs the full session save through the viewer save
//! pipeline (`save_compositor::compose_full_chunk_save` +
//! `save_transaction::prepare_full` quit-loop transaction +
//! `save_publish::publish_full_copy` staged NOREPLACE publish with
//! `level.dat_old` rotation) on the disposable per-case world copy under
//! `--work-root/case-<id>-rust/world`. The published first save is retained
//! at `--retained/<case_id>/first` (the row point, or `second` for the
//! `second-save` case, which runs a second quit save without re-reading
//! `ei`). Other cases then reload the first save, apply one continuation
//! edit (plus Health-1 for player cases), publish again from the retained
//! copy and reload once more, proving reopen/continue.
//!
//! Stdout is one raw row per case in the `save_full_run.py` protocol
//! (`case_id row_point point_last_played point_size_on_disk first_alloc_delta
//! second_alloc_delta point_level_old_status new_region_status reload_native
//! retained_dir`); the `--audit` JSON carries every key
//! `save_full_corpus.canonical_row` reads. All rows are accumulated in
//! memory: any late validation error leaves stdout empty, reports on
//! stderr and exits non-zero. The pristine input copy and each case source
//! copy are only read (publishing snapshots them); the pristine copy is
//! re-hashed at the end.

#[cfg(target_os = "linux")]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match imp::run(&args) {
        Ok(output) => {
            use std::io::Write as _;
            let stdout = std::io::stdout();
            let mut handle = stdout.lock();
            if handle.write_all(output.as_bytes()).is_err() {
                std::process::exit(1);
            }
        }
        Err(error) => {
            eprintln!("save_full_probe: {error}");
            std::process::exit(2);
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("save_full_probe: staged publish is supported on Linux only");
    std::process::exit(2);
}

#[cfg(target_os = "linux")]
mod imp {
    use std::collections::{BTreeMap, BTreeSet};
    use std::fmt::Write as _;
    use std::io::{Read, Write as _};
    use std::path::{Path, PathBuf};

    use beta_core::{
        chunk::{BlockData, ChunkData},
        height_map::scan_chunk_height_map,
        light::opacity_level,
        nbt::{Limits, Tag},
        region::{RegionFile, RegionLimits},
        region_edit::native_timestamp,
        save::{
            NativeChunkSaveState, NativeInventoryStack, NativeLevelState, NativePlayerState,
            chunks_projection, last_played_status, level_dat_old_status, level_data_fields,
            level_known_sha256, named_tag_sha256, native_player_tag, new_region_status,
            read_level_root, regions_projection, sha256_hex, size_on_disk_status,
        },
        world::{LoadedChunk, load_chunk_nbt},
    };
    use beta_viewer::{
        save_compositor::FullBlockEdit,
        save_publish::{SaveBaseline, publish_full_copy},
        save_transaction::{FullChunkWork, FullRegionSource, prepare_full},
    };

    const INPUT_FILES: [&str; 5] = [
        "level.dat",
        "region/r.-1.-1.mcr",
        "region/r.-1.0.mcr",
        "region/r.0.-1.mcr",
        "region/r.0.0.mcr",
    ];
    const REGION_COORDS: [(i32, i32); 4] = [(-1, -1), (-1, 0), (0, -1), (0, 0)];
    type OwnedRegionSource = ((i32, i32), Option<Vec<u8>>);
    type LoadedLevel = (Vec<u8>, NativeLevelState, Vec<(String, Tag)>);
    type LiveAndJournal = (
        BTreeMap<(i32, i32), ChunkData>,
        BTreeMap<(i32, i32), Vec<FullBlockEdit>>,
    );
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

    fn scene_chunks() -> Vec<(i32, i32)> {
        (SCENE_MIN..=SCENE_MAX)
            .flat_map(|cz| (SCENE_MIN..=SCENE_MAX).map(move |cx| (cx, cz)))
            .collect()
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

    #[derive(Debug)]
    struct Config {
        pristine: PathBuf,
        work_root: PathBuf,
        retained: PathBuf,
        audit: PathBuf,
        now_ms: Option<i64>,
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
        if raw.last() != Some(&b'\n') || raw.contains(&b'\r') {
            return Err("corpus must use LF line endings and end with LF".to_owned());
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
                    if !fields[index].is_empty() {
                        for token in fields[index].split(';') {
                            let parts: Vec<&str> = token.split(':').collect();
                            if parts.len() != 4 {
                                return Err(format!(
                                    "corpus line {number}: invalid inventory token"
                                ));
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
                                return Err(format!(
                                    "corpus line {number}: inventory outside contract"
                                ));
                            }
                            if inventory.iter().any(|other| other[0] == slot) {
                                return Err(format!(
                                    "corpus line {number}: duplicate inventory slot"
                                ));
                            }
                            inventory.push(entry);
                        }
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
                    if seen.len() != 25 || seen != scene_chunks().into_iter().collect() {
                        return Err("all25 must edit each chunk exactly once".to_owned());
                    }
                }
                "cross-region" => {
                    let seen: BTreeSet<(i32, i32)> =
                        case.edits.iter().map(|edit| (edit.cx, edit.cz)).collect();
                    let expected: BTreeSet<(i32, i32)> =
                        [(-1, -1), (0, -1), (-1, 0), (0, 0)].into_iter().collect();
                    if case.edits.len() != 4 || seen != expected {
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

    // -----------------------------------------------------------------------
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

    fn region_names(dir: &Path) -> Result<Vec<String>, String> {
        let region = dir.join("region");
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

    fn region_path(dir: &Path, rx: i32, rz: i32) -> PathBuf {
        dir.join(format!("region/r.{rx}.{rz}.mcr"))
    }

    fn load_level(dir: &Path) -> Result<LoadedLevel, String> {
        let bytes = read_regular(&dir.join("level.dat"))?;
        let root = read_level_root(&bytes).map_err(|error| error.to_string())?;
        let fields = level_data_fields(&root)
            .map_err(|error| error.to_string())?
            .to_vec();
        let state =
            NativeLevelState::from_data_fields(&fields).map_err(|error| error.to_string())?;
        Ok((bytes, state, fields))
    }

    fn data_long(level_bytes: &[u8], name: &'static str) -> Result<i64, String> {
        let root = read_level_root(level_bytes).map_err(|error| error.to_string())?;
        let fields = level_data_fields(&root).map_err(|error| error.to_string())?;
        match beta_core::save::compound_field(fields, name).map_err(|error| error.to_string())? {
            Tag::Long(value) => Ok(*value),
            _ => Err(format!("Data.{name} is not a Long")),
        }
    }

    fn load_chunk_from(
        region_bytes: &BTreeMap<(i32, i32), Vec<u8>>,
        cx: i32,
        cz: i32,
    ) -> Result<LoadedChunk, String> {
        let bytes = region_bytes
            .get(&(cx >> 5, cz >> 5))
            .ok_or_else(|| format!("region {},{} is absent", cx >> 5, cz >> 5))?;
        let region = RegionFile::open(bytes, RegionLimits::default())
            .map_err(|error| format!("region {cx},{cz}: {error}"))?;
        let record = region
            .read_local((cx & 31) as u8, (cz & 31) as u8)
            .map_err(|error| format!("region {cx},{cz}: {error}"))?
            .ok_or_else(|| format!("chunk absent {cx},{cz}"))?;
        load_chunk_nbt(record.nbt, (cx, cz), Limits::default())
            .map_err(|error| format!("chunk {cx},{cz}: {error}"))
    }

    fn read_regions(dir: &Path) -> Result<BTreeMap<(i32, i32), Vec<u8>>, String> {
        let mut regions = BTreeMap::new();
        for (rx, rz) in REGION_COORDS {
            let path = region_path(dir, rx, rz);
            if path.is_file() {
                regions.insert((rx, rz), read_regular(&path)?);
            }
        }
        Ok(regions)
    }

    fn load_chunk_in_dir(dir: &Path, cx: i32, cz: i32) -> Result<Option<LoadedChunk>, String> {
        let path = region_path(dir, cx >> 5, cz >> 5);
        if !path.is_file() {
            return Ok(None);
        }
        let regions = BTreeMap::from([((cx >> 5, cz >> 5), read_regular(&path)?)]);
        load_chunk_from(&regions, cx, cz).map(Some)
    }

    fn opacity_table() -> [u8; 256] {
        let mut table = [0_u8; 256];
        for (index, slot) in table.iter_mut().enumerate() {
            *slot = opacity_level(index as u8);
        }
        table
    }

    fn native_player(spec: &PlayerSpec) -> NativePlayerState {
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
                .map(|entry| NativeInventoryStack {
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

    fn apply_one_edit(data: &mut ChunkData, edit: &Edit) -> Result<FullBlockEdit, String> {
        let block = data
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
        data.set(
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
        Ok(FullBlockEdit {
            x: edit.x as u8,
            y: edit.y as u8,
            z: edit.z as u8,
            old_id: edit.old_id as u8,
            new_id: edit.new_id as u8,
            old_meta: edit.old_meta as u8,
            new_meta: edit.new_meta as u8,
        })
    }

    fn build_live(
        loaded: &BTreeMap<(i32, i32), LoadedChunk>,
        edits: &[Edit],
    ) -> Result<LiveAndJournal, String> {
        let mut live: BTreeMap<(i32, i32), ChunkData> = loaded
            .iter()
            .map(|(coords, chunk)| (*coords, chunk.data.clone()))
            .collect();
        let mut journal: BTreeMap<(i32, i32), Vec<FullBlockEdit>> = BTreeMap::new();
        for edit in edits {
            let data = live
                .get_mut(&(edit.cx, edit.cz))
                .ok_or_else(|| format!("edited chunk {},{} was not loaded", edit.cx, edit.cz))?;
            let journal_edit = apply_one_edit(data, edit)?;
            journal
                .entry((edit.cx, edit.cz))
                .or_default()
                .push(journal_edit);
        }
        Ok((live, journal))
    }

    fn works_for<'a>(
        coords: &[(i32, i32)],
        loaded: &'a BTreeMap<(i32, i32), LoadedChunk>,
        live: &'a BTreeMap<(i32, i32), ChunkData>,
        journal: &'a BTreeMap<(i32, i32), Vec<FullBlockEdit>>,
        time: i64,
    ) -> Result<Vec<FullChunkWork<'a>>, String> {
        let mut works = Vec::new();
        for coord in coords {
            let source = loaded
                .get(coord)
                .ok_or_else(|| format!("chunk {coord:?} was not loaded"))?;
            let live_data = live
                .get(coord)
                .ok_or_else(|| format!("live chunk {coord:?} was not built"))?;
            let edits: &[FullBlockEdit] = journal.get(coord).map_or(&[], Vec::as_slice);
            works.push(FullChunkWork {
                coords: *coord,
                source,
                live: live_data,
                edits,
                save_state: NativeChunkSaveState {
                    dirty: !edits.is_empty(),
                    entity_dirty: !source.entities.is_empty(),
                    last_save: time,
                    save_disabled: false,
                },
            });
        }
        Ok(works)
    }

    fn sorted_keys(fields: &[(String, Tag)]) -> Vec<String> {
        let mut keys: Vec<String> = fields.iter().map(|(name, _)| name.clone()).collect();
        keys.sort();
        keys
    }

    /// Verify one written point: every expected edit is present, and a
    /// present player matches the native writer bytes exactly.
    fn verify_point(
        dir: &Path,
        case_id: &str,
        applied_edits: &[Edit],
        expected_player: Option<&NativePlayerState>,
        source_player_keys: &[String],
    ) -> Result<(i64, i64, Vec<String>, String), String> {
        let (_bytes, _state, fields) = load_level(dir)?;
        let mut written_keys = Vec::new();
        let mut dropped = "-".to_owned();
        if let Some(expected) = expected_player {
            let written = fields
                .iter()
                .find(|(name, _)| name == "Player")
                .map(|(_, tag)| tag)
                .ok_or_else(|| format!("{case_id}: written Player is absent"))?;
            let expected_tag = native_player_tag(expected).map_err(|error| error.to_string())?;
            let written_hash =
                named_tag_sha256("Player", written).map_err(|error| error.to_string())?;
            let expected_hash =
                named_tag_sha256("Player", &expected_tag).map_err(|error| error.to_string())?;
            if written_hash != expected_hash {
                return Err(format!(
                    "{case_id}: reloaded player differs from the native writer"
                ));
            }
            let Tag::Compound(written_fields) = written else {
                return Err(format!("{case_id}: written Player is not a compound"));
            };
            written_keys = sorted_keys(written_fields);
            let gone: Vec<String> = source_player_keys
                .iter()
                .filter(|key| !written_keys.contains(key))
                .cloned()
                .collect();
            if !gone.is_empty() {
                dropped = gone.join(",");
            }
        }
        let mut affected: BTreeSet<(i32, i32)> = BTreeSet::new();
        for edit in applied_edits {
            affected.insert((edit.cx, edit.cz));
        }
        let mut reload_entities = -1i64;
        let mut reload_tiles = -1i64;
        for (cx, cz) in &affected {
            let loaded = load_chunk_in_dir(dir, *cx, *cz)?
                .ok_or_else(|| format!("{case_id}: reloaded chunk absent {cx},{cz}"))?;
            for edit in applied_edits
                .iter()
                .filter(|edit| edit.cx == *cx && edit.cz == *cz)
            {
                let block = loaded
                    .data
                    .get(edit.x as u8, edit.y as u8, edit.z as u8)
                    .map_err(|error| error.to_string())?;
                if i32::from(block.id) != edit.new_id || i32::from(block.metadata) != edit.new_meta
                {
                    return Err(format!(
                        "{case_id}: edit missing after reload at {cx},{cz} {},{},{}",
                        edit.x, edit.y, edit.z
                    ));
                }
            }
            if (*cx, *cz) == (0, -3) {
                reload_entities = loaded.entities.len() as i64;
            }
            if (*cx, *cz) == (1, 1) {
                reload_tiles = loaded.tile_entities.len() as i64;
            }
        }
        Ok((reload_entities, reload_tiles, written_keys, dropped))
    }

    fn find_stone(data: &ChunkData, case: &Case) -> Result<(u8, u8, u8, u8), String> {
        for y in 0..128u8 {
            for z in 0..16u8 {
                for x in 0..16u8 {
                    let block = data.get(x, y, z).map_err(|error| error.to_string())?;
                    if block.id != 1 {
                        continue;
                    }
                    let excluded = case.edits.iter().any(|edit| {
                        edit.cx == 0
                            && edit.cz == 0
                            && edit.x == i32::from(x)
                            && edit.y == i32::from(y)
                            && edit.z == i32::from(z)
                    });
                    if !excluded {
                        return Ok((x, y, z, block.metadata));
                    }
                }
            }
        }
        Err("no continuation stone".to_owned())
    }

    // -----------------------------------------------------------------------
    // Minimal JSON writer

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

    // -----------------------------------------------------------------------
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

        let pristine_json: Vec<(String, Json)> = pristine_hashes
            .iter()
            .map(|(name, hash)| ((*name).to_owned(), json_str(hash)))
            .collect();
        let document = Json::Obj(vec![
            ("side".to_owned(), json_str("rust")),
            ("probe".to_owned(), json_str("save_full_probe")),
            ("corpus_sha256".to_owned(), json_str(&sha256_hex(corpus))),
            (
                "pristine_hashes_before".to_owned(),
                Json::Obj(pristine_json.clone()),
            ),
            ("pristine_hashes_after".to_owned(), Json::Obj(pristine_json)),
            ("cases".to_owned(), Json::Obj(audits)),
        ]);
        write_new_file(&audit_path, (json_text(&document) + "\n").as_bytes())?;
        Ok(rows)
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
        let timestamp = native_timestamp(now_ms);
        let case_root = work_root.join(format!("case-{}-rust", case.id));
        let world = case_root.join("world");
        if is_symlink(&world) || !world.is_dir() {
            return Err(format!("{}: case world copy is missing", case.id));
        }
        if read_regular(&world.join(".save-case-copy"))? != CASE_MARKER.as_bytes() {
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

        let (source_level_bytes, source_level_state, source_fields) = load_level(&world)?;
        let source_last_played = source_level_state.last_played;
        let source_size_on_disk = source_level_state.size_on_disk;
        let source_level_sha = sha256_hex(&source_level_bytes);
        let mut level_state = source_level_state.clone();
        if let Some(clock) = case.clock {
            level_state.time = clock;
        }
        if let Some(weather) = case.weather {
            level_state.rain_time = weather[0];
            level_state.raining = weather[1] != 0;
            level_state.thunder_time = weather[2];
            level_state.thundering = weather[3] != 0;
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

        let region_names_before = region_names(&world)?;
        let region_bytes = read_regions(&world)?;
        for (rx, rz) in REGION_COORDS {
            if !region_bytes.contains_key(&(rx, rz)) {
                return Err(format!("{}: source region {rx},{rz} is absent", case.id));
            }
        }
        let opacity = opacity_table();
        let mut loaded: BTreeMap<(i32, i32), LoadedChunk> = BTreeMap::new();
        let mut height_scan_mismatches = 0usize;
        for (cx, cz) in scene_chunks() {
            let chunk = load_chunk_from(&region_bytes, cx, cz)?;
            let (scan, _) = scan_chunk_height_map(chunk.data.raw_arrays().0, &opacity)
                .map_err(|error| error.to_string())?;
            height_scan_mismatches += scan
                .iter()
                .zip(chunk.height_map.iter())
                .filter(|(left, right)| left != right)
                .count();
            loaded.insert((cx, cz), chunk);
        }
        let source_entities = if case.id == "entity" {
            loaded
                .get(&(0, -3))
                .map(|chunk| chunk.entities.len() as i64)
                .unwrap_or(-1)
        } else {
            -1
        };
        let source_tiles = match &case.inject {
            Some(inject) => loaded
                .get(&(inject.cx, inject.cz))
                .map(|chunk| chunk.tile_entities.len() as i64)
                .unwrap_or(-1),
            None => -1,
        };

        let is_second = case.id == "second-save";
        let first_pass_len = if is_second {
            case.edits.len() - 1
        } else {
            case.edits.len()
        };
        let (live, journal) = build_live(&loaded, &case.edits[..first_pass_len])?;
        let player = case.player.as_ref().map(native_player);
        let scene = scene_chunks();
        let works = works_for(&scene, &loaded, &live, &journal, level_state.time)?;

        let dropped = case.drop_region;
        let sources_owned: Vec<OwnedRegionSource> = REGION_COORDS
            .iter()
            .map(|coords| {
                let bytes = if dropped == Some([coords.0, coords.1]) {
                    None
                } else {
                    region_bytes.get(coords).cloned()
                };
                (*coords, bytes)
            })
            .collect();
        let sources: Vec<FullRegionSource<'_>> = sources_owned
            .iter()
            .map(|(coords, bytes)| (*coords, bytes.as_deref()))
            .collect();
        let prepared = prepare_full(
            &level_state,
            player.as_ref(),
            &works,
            &sources,
            now_ms,
            timestamp,
        )
        .map_err(|error| format!("{}: first save: {error}", case.id))?;
        let first_delta = i64::try_from(prepared.allocation_delta_bytes)
            .map_err(|_| format!("{}: first allocation delta overflow", case.id))?;

        let baseline_regions: BTreeMap<(i32, i32), &[u8]> = {
            let mut map = BTreeMap::new();
            for (rx, rz) in REGION_COORDS {
                let is_dropped = dropped == Some([rx, rz]);
                if !is_dropped {
                    map.insert((rx, rz), region_bytes[&(rx, rz)].as_slice());
                }
            }
            map
        };
        let first_dir = publish_full_copy(
            &world,
            &retained_case,
            std::ffi::OsStr::new(".stage-first"),
            std::ffi::OsStr::new("first"),
            &SaveBaseline {
                level_gzip: &source_level_bytes,
                regions: baseline_regions,
            },
            &prepared.candidate,
        )
        .map_err(|error| format!("{}: first publish: {error}", case.id))?;
        drop(works);
        drop(live);
        drop(journal);

        let first_level_bytes = read_regular(&first_dir.join("level.dat"))?;
        let first_level_sha = sha256_hex(&first_level_bytes);
        let first_size_on_disk = data_long(&first_level_bytes, "SizeOnDisk")?;
        let first_last_played = data_long(&first_level_bytes, "LastPlayed")?;
        if first_size_on_disk != source_size_on_disk {
            return Err(format!(
                "{}: first save SizeOnDisk {first_size_on_disk} differs from source {source_size_on_disk}",
                case.id
            ));
        }
        let first_old_sha = read_optional_regular(&first_dir.join("level.dat_old"))?
            .map(|bytes| sha256_hex(&bytes));
        let first_old_status = level_dat_old_status(
            first_old_sha.as_deref(),
            "first",
            &source_level_sha,
            &first_level_sha,
        )
        .to_owned();
        if first_old_status != "source" {
            return Err(format!(
                "{}: first save level.dat_old is {first_old_status}",
                case.id
            ));
        }

        let (mut reload_entities, mut reload_tiles, mut written_player_keys, mut dropped_fields) =
            verify_point(
                &first_dir,
                &case.id,
                &case.edits[..first_pass_len],
                player.as_ref(),
                &source_player_keys,
            )?;
        if case.id != "entity" {
            reload_entities = -1;
        }
        if case.inject.is_none() {
            reload_tiles = -1;
        }

        let mut second_level_sha: Option<String> = None;
        let mut second_old_sha: Option<String> = None;
        let mut second_old_status: Option<String> = None;
        let mut second_last_played: Option<i64> = None;
        let mut second_size_on_disk: Option<i64> = None;
        let mut second_delta: i64 = -1;
        let point: String;
        let point_old_status: String;
        let point_last_played: i64;
        let point_size_on_disk: i64;
        let point_dir: PathBuf;

        if is_second {
            // Second quit save without re-reading ei: the level state keeps
            // the accumulated SizeOnDisk from the first save.
            let last_edit = &case.edits[case.edits.len() - 1];
            let loaded_first = load_chunk_in_dir(&first_dir, last_edit.cx, last_edit.cz)?
                .ok_or_else(|| format!("{}: first-save chunk is absent", case.id))?;
            let mut live_second = loaded_first.data.clone();
            let second_journal_edit = apply_one_edit(&mut live_second, last_edit)?;
            let second_journal = [second_journal_edit];
            let mut loaded_map = BTreeMap::new();
            loaded_map.insert((last_edit.cx, last_edit.cz), loaded_first);
            let mut live_map = BTreeMap::new();
            live_map.insert((last_edit.cx, last_edit.cz), live_second);
            let mut journal_map = BTreeMap::new();
            journal_map.insert((last_edit.cx, last_edit.cz), second_journal.to_vec());
            let coord = [(last_edit.cx, last_edit.cz)];
            let works2 = works_for(
                &coord,
                &loaded_map,
                &live_map,
                &journal_map,
                level_state.time,
            )?;
            let mut level2 = level_state.clone();
            level2.size_on_disk = source_size_on_disk
                .checked_add(first_delta)
                .ok_or_else(|| format!("{}: SizeOnDisk accumulation overflows", case.id))?;
            let first_regions = read_regions(&first_dir)?;
            let sources2_owned: Vec<OwnedRegionSource> = REGION_COORDS
                .iter()
                .map(|coords| (*coords, first_regions.get(coords).cloned()))
                .collect();
            let sources2: Vec<FullRegionSource<'_>> = sources2_owned
                .iter()
                .map(|(coords, bytes)| (*coords, bytes.as_deref()))
                .collect();
            let prepared2 = prepare_full(&level2, None, &works2, &sources2, now_ms, timestamp)
                .map_err(|error| format!("{}: second save: {error}", case.id))?;
            second_delta = i64::try_from(prepared2.allocation_delta_bytes)
                .map_err(|_| format!("{}: second allocation delta overflow", case.id))?;
            let baseline2_regions: BTreeMap<(i32, i32), &[u8]> = REGION_COORDS
                .iter()
                .map(|coords| (*coords, first_regions[coords].as_slice()))
                .collect();
            let second_dir = publish_full_copy(
                &first_dir,
                &retained_case,
                std::ffi::OsStr::new(".stage-second"),
                std::ffi::OsStr::new("second"),
                &SaveBaseline {
                    level_gzip: &first_level_bytes,
                    regions: baseline2_regions,
                },
                &prepared2.candidate,
            )
            .map_err(|error| format!("{}: second publish: {error}", case.id))?;
            let second_level_bytes = read_regular(&second_dir.join("level.dat"))?;
            let sha = sha256_hex(&second_level_bytes);
            let old = read_optional_regular(&second_dir.join("level.dat_old"))?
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
            if second_size_on_disk != Some(source_size_on_disk + first_delta) {
                return Err(format!(
                    "{}: second save SizeOnDisk did not accumulate",
                    case.id
                ));
            }
            if old_status != "first-save" {
                return Err(format!(
                    "{}: second save level.dat_old is {old_status}",
                    case.id
                ));
            }
            let (re_entities, re_tiles, keys2, dropped2) = verify_point(
                &second_dir,
                &case.id,
                &case.edits,
                None,
                &source_player_keys,
            )?;
            let _ = (re_entities, re_tiles, keys2, dropped2);
            second_level_sha = Some(sha);
            second_old_sha = old;
            second_old_status = Some(old_status);
            point = "second".to_owned();
            point_old_status = second_old_status.clone().expect("just captured");
            point_last_played = second_last_played.expect("just captured");
            point_size_on_disk = second_size_on_disk.expect("just captured");
            point_dir = second_dir;
        } else {
            // Continuation: reload the first save, edit once more, publish
            // again from the retained copy and reload-the-continuation.
            let loaded00 = load_chunk_in_dir(&first_dir, 0, 0)?
                .ok_or_else(|| format!("{}: continuation chunk absent", case.id))?;
            let (tx, ty, tz, tmeta) = find_stone(&loaded00.data, case)?;
            let mut live00 = loaded00.data.clone();
            live00
                .set(
                    tx,
                    ty,
                    tz,
                    BlockData {
                        id: 3,
                        metadata: 0,
                        ..loaded00
                            .data
                            .get(tx, ty, tz)
                            .map_err(|error| error.to_string())?
                    },
                )
                .map_err(|error| error.to_string())?;
            let cont_edit = FullBlockEdit {
                x: tx,
                y: ty,
                z: tz,
                old_id: 1,
                new_id: 3,
                old_meta: tmeta,
                new_meta: 0,
            };
            let player2 = player.as_ref().map(|player| {
                let mut next = player.clone();
                next.health -= 1;
                next
            });
            let (_first_recheck, level2_state, _fields2) = load_level(&first_dir)?;
            let loaded_map = BTreeMap::from([((0, 0), loaded00)]);
            let mut live_map = BTreeMap::new();
            live_map.insert((0, 0), live00);
            let mut journal_map = BTreeMap::new();
            journal_map.insert((0, 0), vec![cont_edit]);
            let works2 = works_for(
                &[(0, 0)],
                &loaded_map,
                &live_map,
                &journal_map,
                level2_state.time,
            )?;
            let first_regions = read_regions(&first_dir)?;
            let sources2_owned: Vec<OwnedRegionSource> = REGION_COORDS
                .iter()
                .map(|coords| (*coords, first_regions.get(coords).cloned()))
                .collect();
            let sources2: Vec<FullRegionSource<'_>> = sources2_owned
                .iter()
                .map(|(coords, bytes)| (*coords, bytes.as_deref()))
                .collect();
            let prepared2 = prepare_full(
                &level2_state,
                player2.as_ref(),
                &works2,
                &sources2,
                now_ms,
                timestamp,
            )
            .map_err(|error| format!("{}: continuation save: {error}", case.id))?;
            let baseline2_regions: BTreeMap<(i32, i32), &[u8]> = REGION_COORDS
                .iter()
                .filter_map(|coords| {
                    first_regions
                        .get(coords)
                        .map(|bytes| (*coords, bytes.as_slice()))
                })
                .collect();
            let continued_dir = publish_full_copy(
                &first_dir,
                &case_root,
                std::ffi::OsStr::new(".stage-continued"),
                std::ffi::OsStr::new("published-continued"),
                &SaveBaseline {
                    level_gzip: &first_level_bytes,
                    regions: baseline2_regions,
                },
                &prepared2.candidate,
            )
            .map_err(|error| format!("{}: continuation publish: {error}", case.id))?;
            let reloaded = load_chunk_in_dir(&continued_dir, 0, 0)?
                .ok_or_else(|| format!("{}: continuation chunk absent after reload", case.id))?;
            if reloaded
                .data
                .get(tx, ty, tz)
                .map_err(|error| error.to_string())?
                .id
                != 3
            {
                return Err(format!(
                    "{}: continuation edit missing after reload",
                    case.id
                ));
            }
            if let Some(expected) = &player2 {
                let (_b, _s, fields) = load_level(&continued_dir)?;
                let written = fields
                    .iter()
                    .find(|(name, _)| name == "Player")
                    .map(|(_, tag)| tag)
                    .ok_or_else(|| format!("{}: continuation Player absent", case.id))?;
                let expected_tag =
                    native_player_tag(expected).map_err(|error| error.to_string())?;
                if named_tag_sha256("Player", written).map_err(|error| error.to_string())?
                    != named_tag_sha256("Player", &expected_tag)
                        .map_err(|error| error.to_string())?
                {
                    return Err(format!("{}: continuation player edit missing", case.id));
                }
            }
            point = "first".to_owned();
            point_old_status = first_old_status.clone();
            point_last_played = first_last_played;
            point_size_on_disk = first_size_on_disk;
            point_dir = first_dir.clone();
        }

        let region_names_after = region_names(&point_dir)?;
        let new_region = if let Some([rx, rz]) = dropped {
            let exists = point_dir.join(format!("region/r.{rx}.{rz}.mcr")).is_file();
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
        if new_region == "violated" {
            return Err(format!("{}: new_region_status is violated", case.id));
        }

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

        canonical_checks(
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

        let audit = Json::Obj(vec![
            ("case_id".to_owned(), json_str(&case.id)),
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
            (
                "first_size_on_disk".to_owned(),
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
                json_str(&dropped_fields),
            ),
            ("source_entities".to_owned(), Json::Int(source_entities)),
            ("reload_entities".to_owned(), Json::Int(reload_entities)),
            ("source_tiles".to_owned(), Json::Int(source_tiles)),
            ("reload_tiles".to_owned(), Json::Int(reload_tiles)),
            ("reload_native".to_owned(), json_str("ok")),
        ]);
        let _ = (&mut written_player_keys, &mut dropped_fields);
        Ok(CaseOutcome { row, audit })
    }

    #[allow(clippy::too_many_arguments)]
    fn canonical_checks(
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
    ) -> Result<(), String> {
        let _ = new_region;
        let level_bytes = read_regular(&point_dir.join("level.dat"))?;
        let root = read_level_root(&level_bytes).map_err(|error| error.to_string())?;
        let data = level_data_fields(&root).map_err(|error| error.to_string())?;
        let _level_hash = level_known_sha256(data).map_err(|error| error.to_string())?;
        let mut chunk_records: Vec<(i32, i32, Option<Vec<u8>>)> = Vec::new();
        for (cx, cz) in scene_chunks() {
            let path = region_path(point_dir, cx >> 5, cz >> 5);
            let record = if path.is_file() {
                let regions = read_regions(point_dir)?;
                let bytes = regions
                    .get(&(cx >> 5, cz >> 5))
                    .ok_or_else(|| format!("region for chunk {cx},{cz} is absent"))?;
                let region = RegionFile::open(bytes, RegionLimits::default())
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
        chunks_projection(
            chunk_records
                .iter()
                .map(|(cx, cz, record)| (*cx, *cz, record.as_deref())),
        )
        .map_err(|error| error.to_string())?;
        let region_files: Vec<(i32, i32, Option<Vec<u8>>)> = REGION_COORDS
            .iter()
            .map(|&(rx, rz)| {
                let path = region_path(point_dir, rx, rz);
                let bytes = if path.is_file() {
                    Some(read_regular(&path)?)
                } else {
                    None
                };
                Ok((rx, rz, bytes))
            })
            .collect::<Result<_, String>>()?;
        regions_projection(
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
        let status = last_played_status(last_played, source_last_played, started_ms, finished_ms);
        if status == "violated" {
            return Err(format!("{case_id}: LastPlayed status is violated"));
        }
        let size = size_on_disk_status(point, size_on_disk, source_size_on_disk, first_alloc_delta);
        if size == "violated" {
            return Err(format!("{case_id}: SizeOnDisk status is violated"));
        }
        let old_sha = read_optional_regular(&point_dir.join("level.dat_old"))?
            .map(|bytes| sha256_hex(&bytes));
        let old =
            level_dat_old_status(old_sha.as_deref(), point, source_level_sha, first_level_sha);
        if old != point_old_status {
            return Err(format!(
                "{case_id}: level.dat_old status {old} differs from the row {point_old_status}"
            ));
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn frozen_corpus_shape_is_strict() {
            let frozen = "# edit\nall25\tedit\t-3\t-3\t3\t1\t0\t1\t3\t0\t0\n";
            // A single-case corpus is rejected: the ten mandatory cases and
            // their exact order are part of the contract.
            assert!(parse_corpus(frozen.as_bytes()).is_err());
            let mut text = String::from("# SAVE-002 corpus\n");
            for id in MANDATORY {
                text.push_str(&format!("{id}\tcase\n"));
            }
            // Case-shape validation rejects placeholder bodies.
            assert!(parse_corpus(text.as_bytes()).is_err());
        }

        #[test]
        fn late_corpus_error_rejects_whole_input() {
            let bad = b"all25\tedit\t-3\t-3";
            assert!(parse_corpus(bad).is_err());
            assert!(parse_corpus(b"").is_err());
            assert!(parse_corpus(b"all25\tcase").is_err());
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
                "--audit".into(),
                "a.json".into(),
            ])
            .unwrap();
            assert!(ok.now_ms.is_none());
            assert!(parse_args(&["--pristine".into(), "p".into()]).is_err());
            assert!(
                parse_args(&[
                    "--pristine".into(),
                    "p".into(),
                    "--work-root".into(),
                    "w".into(),
                    "--retained".into(),
                    "r".into(),
                    "--audit".into(),
                    "a.json".into(),
                    "--bogus".into(),
                    "x".into(),
                ])
                .is_err()
            );
        }
    }
}
