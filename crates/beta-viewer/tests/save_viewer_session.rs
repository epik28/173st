//! End-to-end synthetic viewer save session: native transaction preparation,
//! staged NOREPLACE publish into a new sibling, Rust reload, a second
//! bounded edit published from the first copy, and a fresh-process restart
//! check. Synthetic worlds only; no user world is touched.
#![cfg(target_os = "linux")]

use beta_core::{
    chunk::{BlockData, ChunkData},
    items::{Inventory, ItemStack},
    nbt::{Limits, NamedTag, Tag, TagType},
    region::{RegionFile, RegionLimits},
    region_edit,
    save::{compound_field, level_data_fields, read_level_root},
    world::load_chunk_nbt,
};
use beta_viewer::{
    player_inventory_save::{PlayerSaveState, saved_eye_position},
    save_compositor::{BlockIdEdit, diff_block_edits},
    save_publish::{PublishError, SaveBaseline, publish_copy},
    save_transaction::{
        NativeChunkChange, NativeRegionChanges, NativeSaveMetadata, prepare_native,
    },
};
use flate2::{Compression, write::GzEncoder};
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT_TEMP: AtomicUsize = AtomicUsize::new(0);

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        for _ in 0..100 {
            let n = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "beta-viewer-save-session-{}-{n}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create temp dir: {error}"),
            }
        }
        panic!("no free temp dir");
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

fn array(bytes: &[u8]) -> Tag {
    Tag::ByteArray(bytes.iter().map(|byte| *byte as i8).collect())
}

fn chunk_root(coords: (i32, i32), chunk: &ChunkData, height: &[u8; 256]) -> NamedTag {
    let (blocks, data, block_light, sky_light) = chunk.raw_arrays();
    NamedTag {
        name: String::new(),
        value: Tag::Compound(vec![(
            "Level".into(),
            Tag::Compound(vec![
                ("xPos".into(), Tag::Int(coords.0)),
                ("zPos".into(), Tag::Int(coords.1)),
                ("LastUpdate".into(), Tag::Long(1437)),
                ("Blocks".into(), array(blocks)),
                ("Data".into(), array(data)),
                ("SkyLight".into(), array(sky_light)),
                ("BlockLight".into(), array(block_light)),
                ("HeightMap".into(), array(height)),
                ("TerrainPopulated".into(), Tag::Byte(1)),
                (
                    "Entities".into(),
                    Tag::List {
                        element_type: TagType::Byte,
                        values: vec![],
                    },
                ),
                (
                    "TileEntities".into(),
                    Tag::List {
                        element_type: TagType::Byte,
                        values: vec![],
                    },
                ),
            ]),
        )]),
    }
}

fn stack_entry(slot: i8, id: i16, count: i8, damage: i16) -> Tag {
    Tag::Compound(vec![
        ("Slot".into(), Tag::Byte(slot)),
        ("id".into(), Tag::Short(id)),
        ("Count".into(), Tag::Byte(count)),
        ("Damage".into(), Tag::Short(damage)),
    ])
}

fn level_root() -> NamedTag {
    let mut armor = match stack_entry(100, 298, 1, 7) {
        Tag::Compound(fields) => fields,
        _ => unreachable!(),
    };
    armor.push(("FutureArmorField".into(), Tag::Int(987)));
    NamedTag {
        name: String::new(),
        value: Tag::Compound(vec![(
            "Data".into(),
            Tag::Compound(vec![
                ("Time".into(), Tag::Long(1437)),
                ("LastPlayed".into(), Tag::Long(111)),
                ("SizeOnDisk".into(), Tag::Long(3407872)),
                ("version".into(), Tag::Int(19132)),
                ("RandomSeed".into(), Tag::Long(42)),
                (
                    "Player".into(),
                    Tag::Compound(vec![
                        (
                            "Pos".into(),
                            Tag::List {
                                element_type: TagType::Double,
                                values: vec![Tag::Double(0.0), Tag::Double(65.0), Tag::Double(0.0)],
                            },
                        ),
                        ("Health".into(), Tag::Short(20)),
                        ("Air".into(), Tag::Short(300)),
                        ("Fire".into(), Tag::Short(0)),
                        ("Score".into(), Tag::Int(99)),
                        ("FallDistance".into(), Tag::Float(2.5)),
                        (
                            "Inventory".into(),
                            Tag::List {
                                element_type: TagType::Compound,
                                values: vec![stack_entry(0, 1, 1, 0), Tag::Compound(armor)],
                            },
                        ),
                    ]),
                ),
            ]),
        )]),
    }
}

fn player_state(health: i16) -> PlayerSaveState {
    let mut inventory = Inventory::new();
    inventory
        .set_slot(0, Some(ItemStack::new(1, 5, 0).unwrap()))
        .unwrap();
    inventory
        .set_slot(35, Some(ItemStack::new(17, 2, 3).unwrap()))
        .unwrap();
    PlayerSaveState {
        position: saved_eye_position([-9.0, 65.0, -5.0]),
        health,
        air: 321,
        fire: -80,
        inventory,
    }
}

fn data_long(root: &NamedTag, name: &'static str) -> i64 {
    let fields = level_data_fields(root).unwrap();
    match compound_field(fields, name).unwrap() {
        Tag::Long(value) => *value,
        _ => panic!("{name} is not a Long"),
    }
}

fn player_field<'a>(root: &'a NamedTag, name: &str) -> &'a Tag {
    let fields = level_data_fields(root).unwrap();
    let Tag::Compound(player) = compound_field(fields, "Player").unwrap() else {
        panic!("Player compound")
    };
    &player
        .iter()
        .find(|(key, _)| key == name)
        .unwrap_or_else(|| panic!("Player.{name} absent"))
        .1
}

fn load_world(dir: &Path) -> (NamedTag, Vec<u8>, beta_core::world::LoadedChunk, Vec<u8>) {
    let level_bytes = fs::read(dir.join("level.dat")).unwrap();
    let root = read_level_root(&level_bytes).unwrap();
    let region_bytes = fs::read(dir.join("region/r.0.0.mcr")).unwrap();
    let region = RegionFile::open(&region_bytes, RegionLimits::default()).unwrap();
    let record = region.read_local(0, 0).unwrap().unwrap();
    let nbt = record.nbt.clone();
    let loaded = load_chunk_nbt(record.nbt, (0, 0), Limits::default()).unwrap();
    (root, region_bytes, loaded, nbt)
}

struct Fixture {
    _temp: Temp,
    source: PathBuf,
    parent: PathBuf,
    level_bytes: Vec<u8>,
    region_bytes: Vec<u8>,
    neighbor_nbt: Vec<u8>,
}

fn fixture() -> Fixture {
    let temp = Temp::new();
    let source = temp.0.join("source");
    let parent = temp.0.join("parent");
    fs::create_dir(&source).unwrap();
    fs::create_dir(source.join("region")).unwrap();
    fs::create_dir(&parent).unwrap();

    let mut old = ChunkData::new();
    for x in [3_u8, 4] {
        old.set(
            x,
            10,
            4,
            BlockData {
                id: 1,
                ..Default::default()
            },
        )
        .unwrap();
    }
    let mut height = [0_u8; 256];
    height[(4 << 4) | 3] = 11;
    height[(4 << 4) | 4] = 11;
    let source_nbt =
        beta_core::nbt::write_named(&chunk_root((0, 0), &old, &height), Limits::default()).unwrap();
    let neighbor_nbt = beta_core::nbt::write_named(
        &chunk_root((1, 0), &ChunkData::new(), &[0; 256]),
        Limits::default(),
    )
    .unwrap();
    let limits = RegionLimits::default();
    let region = region_edit::replace_local(&vec![0; 8192], 0, 0, &source_nbt, 5, limits).unwrap();
    let region = region_edit::replace_local(&region, 1, 0, &neighbor_nbt, 6, limits).unwrap();
    let level_bytes = gzip(&beta_core::nbt::write_named(&level_root(), Limits::default()).unwrap());
    fs::write(source.join("level.dat"), &level_bytes).unwrap();
    fs::write(source.join("region/r.0.0.mcr"), &region).unwrap();
    fs::write(source.join("keep.txt"), b"retained").unwrap();
    Fixture {
        _temp: temp,
        source,
        parent,
        level_bytes,
        region_bytes: region,
        neighbor_nbt,
    }
}

fn prepare_from(
    dir: &Path,
    state: &PlayerSaveState,
    edits: &[BlockIdEdit],
    now_ms: i64,
) -> (
    beta_viewer::save_transaction::PreparedNativeSave,
    NamedTag,
    Vec<u8>,
) {
    let (root, region_bytes, loaded, _) = load_world(dir);
    let source_size = data_long(&root, "SizeOnDisk");
    let timestamp = region_edit::native_timestamp(now_ms);
    let change = NativeChunkChange {
        coords: (0, 0),
        source_nbt: &loaded.raw_nbt,
        loaded: &loaded,
        edits,
        timestamp,
    };
    let batches = if edits.is_empty() {
        Vec::new()
    } else {
        vec![NativeRegionChanges {
            region_coords: (0, 0),
            source: &region_bytes,
            chunks: std::slice::from_ref(&change),
        }]
    };
    let prepared = prepare_native(
        &root,
        Some(state),
        &batches,
        Some(NativeSaveMetadata {
            now_ms,
            source_size_on_disk: source_size,
        }),
    )
    .unwrap();
    (prepared, root, region_bytes)
}

#[test]
fn session_restart_child() {
    if let Some(path) = std::env::var_os("BETA_SAVE_SESSION_DIR") {
        let dir = Path::new(&path);
        let (root, _region, loaded, _nbt) = load_world(dir);
        assert_eq!(data_long(&root, "RandomSeed"), 42);
        assert_eq!(
            player_field(&root, "Health"),
            &Tag::Short(18),
            "continued health reloads in a fresh process"
        );
        assert_eq!(loaded.data.get(3, 10, 4).unwrap().id, 3);
        assert_eq!(loaded.data.get(4, 10, 4).unwrap().id, 3);
    }
}

#[test]
fn publishes_sibling_reloads_continues_and_restarts() {
    let fix = fixture();
    let now_ms: i64 = 1_800_000_000_000;

    // First save: block (3,10,4) 1 -> 3 plus corpus player state.
    let (root, _region_bytes, loaded, _nbt) = load_world(&fix.source);
    let mut edited = loaded.data.clone();
    edited
        .set(
            3,
            10,
            4,
            BlockData {
                id: 3,
                ..loaded.data.get(3, 10, 4).unwrap()
            },
        )
        .unwrap();
    let edits = diff_block_edits(&loaded.data, &edited).unwrap();
    assert_eq!(
        edits,
        vec![BlockIdEdit {
            x: 3,
            y: 10,
            z: 4,
            old_id: 1,
            new_id: 3,
        }]
    );
    let state = player_state(17);
    let (prepared, _root2, _rb) = prepare_from(&fix.source, &state, &edits, now_ms);
    let _ = &root;
    let baseline = SaveBaseline {
        level_gzip: &fix.level_bytes,
        regions: BTreeMap::from([((0, 0), fix.region_bytes.as_slice())]),
    };
    let published1 = publish_copy(
        &fix.source,
        &fix.parent,
        OsStr::new(".stage-1"),
        OsStr::new("published-1"),
        &baseline,
        &prepared.candidate,
    )
    .unwrap();

    // Source snapshot and pristine inputs are untouched.
    assert_eq!(
        fs::read(fix.source.join("level.dat")).unwrap(),
        fix.level_bytes
    );
    assert_eq!(
        fs::read(fix.source.join("region/r.0.0.mcr")).unwrap(),
        fix.region_bytes
    );
    assert_eq!(fs::read(published1.join("keep.txt")).unwrap(), b"retained");

    // Reload the published sibling: player, chunk and neighbor all check out;
    // Score is dropped by the native writer, armor stays opaque.
    let (root1, _region1, loaded1, _nbt1) = load_world(&published1);
    assert_eq!(data_long(&root1, "LastPlayed"), now_ms);
    assert_eq!(player_field(&root1, "Health"), &Tag::Short(17));
    assert_eq!(player_field(&root1, "Air"), &Tag::Short(321));
    assert_eq!(player_field(&root1, "Fire"), &Tag::Short(-80));
    let fields = level_data_fields(&root1).unwrap();
    let Tag::Compound(player) = compound_field(fields, "Player").unwrap() else {
        panic!("player")
    };
    assert!(!player.iter().any(|(name, _)| name == "Score"));
    assert_eq!(
        player
            .iter()
            .find(|(name, _)| name == "FallDistance")
            .map(|(_, value)| value),
        Some(&Tag::Float(2.5))
    );
    let Tag::List { values, .. } = player_field(&root1, "Inventory").clone() else {
        panic!("inventory list")
    };
    let armor = values
        .iter()
        .find(|entry| matches!(entry, Tag::Compound(fields) if fields.contains(&("Slot".into(), Tag::Byte(100)))))
        .expect("armor preserved");
    let Tag::Compound(armor_fields) = armor else {
        panic!("armor compound")
    };
    assert!(armor_fields.contains(&("FutureArmorField".into(), Tag::Int(987))));
    assert_eq!(loaded1.data.get(3, 10, 4).unwrap().id, 3);
    assert_eq!(loaded1.last_update, 1437);
    let region1_bytes = fs::read(published1.join("region/r.0.0.mcr")).unwrap();
    let region1 = RegionFile::open(&region1_bytes, RegionLimits::default()).unwrap();
    assert_eq!(
        region1.read_local(1, 0).unwrap().unwrap().nbt,
        fix.neighbor_nbt,
        "neighbor slot untouched"
    );
    let first_level_bytes = fs::read(published1.join("level.dat")).unwrap();
    let first_region_bytes = region1_bytes.clone();

    // Second save from the published copy: (4,10,4) 1 -> 3 and Health 18.
    let mut edited2 = loaded1.data.clone();
    edited2
        .set(
            4,
            10,
            4,
            BlockData {
                id: 3,
                ..loaded1.data.get(4, 10, 4).unwrap()
            },
        )
        .unwrap();
    let edits2 = diff_block_edits(&loaded1.data, &edited2).unwrap();
    let state2 = player_state(18);
    let (prepared2, _root3, region1b) = prepare_from(&published1, &state2, &edits2, now_ms);
    let baseline2 = SaveBaseline {
        level_gzip: &first_level_bytes,
        regions: BTreeMap::from([((0, 0), region1b.as_slice())]),
    };
    let published2 = publish_copy(
        &published1,
        &fix.parent,
        OsStr::new(".stage-2"),
        OsStr::new("published-2"),
        &baseline2,
        &prepared2.candidate,
    )
    .unwrap();

    // First published copy is the retained first save: untouched by save two.
    assert_eq!(
        fs::read(published1.join("level.dat")).unwrap(),
        first_level_bytes
    );
    assert_eq!(
        fs::read(published1.join("region/r.0.0.mcr")).unwrap(),
        first_region_bytes
    );
    let (root2, _region2, loaded2, _nbt2) = load_world(&published2);
    assert_eq!(player_field(&root2, "Health"), &Tag::Short(18));
    assert_eq!(loaded2.data.get(3, 10, 4).unwrap().id, 3);
    assert_eq!(loaded2.data.get(4, 10, 4).unwrap().id, 3);

    // Restart: a fresh process reloads the continued session.
    let status = Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg("session_restart_child")
        .arg("--nocapture")
        .env("BETA_SAVE_SESSION_DIR", &published2)
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn atomic_failure_and_no_replace_races_leave_no_destination() {
    let fix = fixture();
    let now_ms: i64 = 1_800_000_000_000;
    let state = player_state(17);

    // Bad journal (wrong old_id) fails preparation; nothing is published.
    let bad = [BlockIdEdit {
        x: 3,
        y: 10,
        z: 4,
        old_id: 4,
        new_id: 3,
    }];
    let (_root, region_bytes, loaded, _nbt) = load_world(&fix.source);
    let change = NativeChunkChange {
        coords: (0, 0),
        source_nbt: &loaded.raw_nbt,
        loaded: &loaded,
        edits: &bad,
        timestamp: region_edit::native_timestamp(now_ms),
    };
    let batches = [NativeRegionChanges {
        region_coords: (0, 0),
        source: &region_bytes,
        chunks: std::slice::from_ref(&change),
    }];
    assert!(
        prepare_native(
            &_root,
            Some(&state),
            &batches,
            Some(NativeSaveMetadata {
                now_ms,
                source_size_on_disk: data_long(&_root, "SizeOnDisk"),
            }),
        )
        .is_err()
    );
    assert!(!fix.parent.join("published-x").exists());

    // Stale baseline: publish refuses before creating the destination.
    let edits = [BlockIdEdit {
        x: 3,
        y: 10,
        z: 4,
        old_id: 1,
        new_id: 3,
    }];
    let (prepared, _root2, _rb) = prepare_from(&fix.source, &state, &edits, now_ms);
    let stale = SaveBaseline {
        level_gzip: b"stale-level",
        regions: BTreeMap::from([((0, 0), fix.region_bytes.as_slice())]),
    };
    assert!(matches!(
        publish_copy(
            &fix.source,
            &fix.parent,
            OsStr::new(".stage-stale"),
            OsStr::new("published-x"),
            &stale,
            &prepared.candidate,
        ),
        Err(PublishError::Invalid(_))
    ));
    assert!(!fix.parent.join("published-x").exists());
    assert_eq!(
        fs::read(fix.parent.join(".stage-stale/level.dat")).unwrap(),
        fix.level_bytes,
        "stage retains the snapshot for inspection"
    );

    // Destination race: pre-existing destination is never overwritten.
    let existing = fix.parent.join("published-x");
    fs::create_dir(&existing).unwrap();
    fs::write(existing.join("keep.txt"), b"original").unwrap();
    let baseline = SaveBaseline {
        level_gzip: &fix.level_bytes,
        regions: BTreeMap::from([((0, 0), fix.region_bytes.as_slice())]),
    };
    assert!(matches!(
        publish_copy(
            &fix.source,
            &fix.parent,
            OsStr::new(".stage-race"),
            OsStr::new("published-x"),
            &baseline,
            &prepared.candidate,
        ),
        Err(PublishError::Io(_))
    ));
    assert_eq!(fs::read(existing.join("keep.txt")).unwrap(), b"original");
    assert_eq!(
        fs::read(fix.source.join("region/r.0.0.mcr")).unwrap(),
        fix.region_bytes
    );
}
