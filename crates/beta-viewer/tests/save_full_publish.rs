//! SAVE-002-A02 full publish integration tests (synthetic worlds only):
//! full quit-loop candidate, staged NOREPLACE publish with native
//! `level.dat_old` rotation, superset baseline with a newly created region,
//! loader-compatible reopen snapshot, and continuation from that snapshot.
#![cfg(target_os = "linux")]

use beta_core::{
    armor_equipment::ArmorPiece,
    chunk::{BlockData, ChunkData},
    height_map::scan_chunk_height_map,
    items::{Inventory, ItemStack},
    light::opacity_level,
    nbt::{Limits, Tag, TagType},
    region::{RegionFile, RegionLimits},
    region_edit::NativeRegionTransaction,
    save::{
        NativeChunkState, NativeLevelState, compound_field, level_data_fields, native_chunk_nbt,
        native_level_gzip, read_level_root, sha256_hex,
    },
    world::{LoadedChunk, load_chunk_nbt},
};
use beta_viewer::{
    player_full_save::{ViewerLivePlayer, armor_stacks_from_pieces},
    save_compositor::FullBlockEdit,
    save_publish::{PublishError, SaveBaseline, prepare_reopen_snapshot, publish_full_copy},
    save_transaction::{FullChunkWork, FullRegionSource, prepare_full},
};
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT_TEMP: AtomicUsize = AtomicUsize::new(0);

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        for _ in 0..100 {
            let n = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "beta-viewer-save-full-publish-{}-{n}",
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

fn opacity_table() -> [u8; 256] {
    let mut table = [0_u8; 256];
    for (index, slot) in table.iter_mut().enumerate() {
        *slot = opacity_level(index as u8);
    }
    table
}

fn make_loaded(
    coords: (i32, i32),
    stones: &[(u8, u8, u8)],
    entities: Vec<Tag>,
    tiles: Vec<Tag>,
) -> LoadedChunk {
    let mut data = ChunkData::new();
    for &(x, y, z) in stones {
        data.set(
            x,
            y,
            z,
            BlockData {
                id: 1,
                ..Default::default()
            },
        )
        .unwrap();
    }
    let (height, _) = scan_chunk_height_map(data.raw_arrays().0, &opacity_table()).unwrap();
    let state = NativeChunkState {
        x: coords.0,
        z: coords.1,
        last_update: 99,
        terrain_populated: true,
        data: &data,
        height_map: &height,
        entities: &entities,
        tile_entities: &tiles,
    };
    let nbt = native_chunk_nbt(&state).unwrap();
    load_chunk_nbt(nbt, coords, Limits::default()).unwrap()
}

fn region_with(chunk: &LoadedChunk) -> Vec<u8> {
    let mut transaction = NativeRegionTransaction::new();
    transaction
        .save_chunk(chunk.x, chunk.z, &chunk.raw_nbt, 5, RegionLimits::default())
        .unwrap();
    let state = transaction
        .get(chunk.x >> 5, chunk.z >> 5)
        .expect("region created");
    state.bytes().to_vec()
}

fn level_state() -> NativeLevelState {
    NativeLevelState {
        random_seed: 42,
        spawn: [0, 64, 0],
        time: 1437,
        size_on_disk: 12345,
        last_played: 111,
        level_name: "Synthetic Full".into(),
        version: 19132,
        rain_time: 10,
        raining: true,
        thunder_time: 20,
        thundering: false,
    }
}

fn source_player_tag() -> Tag {
    Tag::Compound(vec![
        (
            "Pos".into(),
            Tag::List {
                element_type: TagType::Double,
                values: vec![Tag::Double(0.0), Tag::Double(65.0), Tag::Double(0.0)],
            },
        ),
        ("Health".into(), Tag::Short(20)),
        ("Score".into(), Tag::Int(99)),
    ])
}

fn live_player(health: i32) -> beta_core::save::NativePlayerState {
    let mut inventory = Inventory::new();
    inventory
        .set_slot(0, Some(ItemStack::new(1, 5, 0).unwrap()))
        .unwrap();
    ViewerLivePlayer {
        saved_pos: [1.0, 66.0, 2.0],
        motion: [0.0, 0.0, 0.0],
        rotation: [30.0, -10.0],
        fall_distance: 1.5,
        fire: 0,
        air: 300,
        on_ground: true,
        health,
        hurt_time: 0,
        death_time: 0,
        attack_time: 0,
        inventory,
        armor_stacks: armor_stacks_from_pieces(&[ArmorPiece::new(298, 3), None, None, None]),
        dimension: 0,
        sleeping: false,
        sleep_timer: 0,
        spawn: Some([0, 64, 0]),
    }
    .native_state()
    .unwrap()
}

fn edit_work<'a>(
    coords: (i32, i32),
    source: &'a LoadedChunk,
    live: &'a ChunkData,
    edits: &'a [FullBlockEdit],
) -> FullChunkWork<'a> {
    FullChunkWork {
        coords,
        source,
        live,
        edits,
        save_state: beta_core::save::NativeChunkSaveState {
            dirty: !edits.is_empty(),
            entity_dirty: !source.entities.is_empty(),
            last_save: 1437,
            save_disabled: false,
        },
    }
}

fn data_long(root: &beta_core::nbt::NamedTag, name: &'static str) -> i64 {
    let fields = level_data_fields(root).unwrap();
    match compound_field(fields, name).unwrap() {
        Tag::Long(value) => *value,
        _ => panic!("{name} is not a Long"),
    }
}

fn load_slot(dir: &Path, rx: i32, rz: i32, lx: u8, lz: u8) -> LoadedChunk {
    let bytes = fs::read(dir.join(format!("region/r.{rx}.{rz}.mcr"))).unwrap();
    let region = RegionFile::open(&bytes, RegionLimits::default()).unwrap();
    let record = region.read_local(lx, lz).unwrap().unwrap();
    load_chunk_nbt(
        record.nbt,
        (rx * 32 + i32::from(lx), rz * 32 + i32::from(lz)),
        Limits::default(),
    )
    .unwrap()
}

#[test]
fn full_publish_rotation_new_region_and_reopen_continue() {
    let temp = Temp::new();
    let source = temp.0.join("source");
    let parent = temp.0.join("parent");
    fs::create_dir(&source).unwrap();
    fs::create_dir(source.join("region")).unwrap();
    fs::create_dir(&parent).unwrap();

    let entity = Tag::Compound(vec![
        ("id".into(), Tag::String("Sheep".into())),
        ("Score".into(), Tag::Int(7)),
    ]);
    let tile = Tag::Compound(vec![
        ("id".into(), Tag::String("Chest".into())),
        ("x".into(), Tag::Int(19)),
    ]);
    let loaded00 = make_loaded(
        (0, 0),
        &[(3, 10, 4), (4, 10, 4)],
        vec![entity.clone()],
        vec![tile.clone()],
    );
    let loaded_new = make_loaded((32, 1), &[(3, 10, 4)], vec![], vec![]);
    let region00 = region_with(&loaded00);
    let source_level_bytes = native_level_gzip(&level_state(), Some(&source_player_tag())).unwrap();
    fs::write(source.join("level.dat"), &source_level_bytes).unwrap();
    fs::write(source.join("region/r.0.0.mcr"), &region00).unwrap();
    fs::write(source.join("keep.txt"), b"retained").unwrap();
    let source_level_hash = sha256_hex(&source_level_bytes);
    let source_region_hash = sha256_hex(&region00);

    let edit = [FullBlockEdit {
        x: 3,
        y: 10,
        z: 4,
        old_id: 1,
        new_id: 3,
        old_meta: 0,
        new_meta: 0,
    }];
    let mut live00 = loaded00.data.clone();
    live00
        .set(
            3,
            10,
            4,
            BlockData {
                id: 3,
                ..Default::default()
            },
        )
        .unwrap();
    let mut live_new = loaded_new.data.clone();
    live_new
        .set(
            3,
            10,
            4,
            BlockData {
                id: 3,
                ..Default::default()
            },
        )
        .unwrap();
    let works = [
        edit_work((0, 0), &loaded00, &live00, &edit),
        edit_work((32, 1), &loaded_new, &live_new, &edit),
    ];
    let sources: [FullRegionSource<'_>; 2] = [((0, 0), Some(&region00[..])), ((1, 0), None)];
    let player = live_player(17);
    let prepared = prepare_full(&level_state(), Some(&player), &works, &sources, 222, 42).unwrap();
    assert_eq!(prepared.saved_chunks, vec![(0, 0), (32, 1)]);
    assert!(prepared.allocation_delta_bytes >= 8192 + 4096);

    // Stale baseline is refused and leaves no destination.
    assert!(matches!(
        publish_full_copy(
            &source,
            &parent,
            OsStr::new(".stage-stale"),
            OsStr::new("published-x"),
            &SaveBaseline {
                level_gzip: b"stale",
                regions: BTreeMap::from([((0, 0), region00.as_slice())]),
            },
            &prepared.candidate,
        ),
        Err(PublishError::Invalid(_))
    ));
    assert!(!parent.join("published-x").exists());

    let baseline_regions: BTreeMap<(i32, i32), &[u8]> =
        BTreeMap::from([((0, 0), region00.as_slice())]);
    let published = publish_full_copy(
        &source,
        &parent,
        OsStr::new(".stage-1"),
        OsStr::new("published-1"),
        &SaveBaseline {
            level_gzip: &source_level_bytes,
            regions: baseline_regions,
        },
        &prepared.candidate,
    )
    .unwrap();

    // Source untouched; snapshot extras carried over.
    assert_eq!(
        sha256_hex(&fs::read(source.join("level.dat")).unwrap()),
        source_level_hash
    );
    assert_eq!(
        sha256_hex(&fs::read(source.join("region/r.0.0.mcr")).unwrap()),
        source_region_hash
    );
    assert_eq!(fs::read(published.join("keep.txt")).unwrap(), b"retained");
    // Rotation: level.dat_old is the source level; new level has first-save
    // SizeOnDisk and the full fresh player (Score dropped, armor present).
    assert_eq!(
        sha256_hex(&fs::read(published.join("level.dat_old")).unwrap()),
        source_level_hash
    );
    let published_level = fs::read(published.join("level.dat")).unwrap();
    let root = read_level_root(&published_level).unwrap();
    assert_eq!(data_long(&root, "SizeOnDisk"), 12345);
    assert_eq!(data_long(&root, "LastPlayed"), 222);
    let fields = level_data_fields(&root).unwrap();
    let Tag::Compound(player_fields) = compound_field(fields, "Player").unwrap() else {
        panic!("Player compound");
    };
    assert!(!player_fields.iter().any(|(name, _)| name == "Score"));
    assert_eq!(player_fields.len(), 18);
    // New region created; entity/tile preserved opaquely.
    assert!(published.join("region/r.1.0.mcr").is_file());
    let chunk00 = load_slot(&published, 0, 0, 0, 0);
    assert_eq!(chunk00.data.get(3, 10, 4).unwrap().id, 3);
    assert_eq!(chunk00.entities.len(), 1);
    assert_eq!(
        beta_core::save::tag_canon(&chunk00.entities[0]).unwrap(),
        beta_core::save::tag_canon(&entity).unwrap()
    );
    assert_eq!(chunk00.tile_entities.len(), 1);
    assert_eq!(
        beta_core::save::tag_canon(&chunk00.tile_entities[0]).unwrap(),
        beta_core::save::tag_canon(&tile).unwrap()
    );
    let chunk_new = load_chunk_nbt(
        RegionFile::open(
            &fs::read(published.join("region/r.1.0.mcr")).unwrap(),
            RegionLimits::default(),
        )
        .unwrap()
        .read_local(0, 1)
        .unwrap()
        .unwrap()
        .nbt,
        (32, 1),
        Limits::default(),
    )
    .unwrap();
    assert_eq!(chunk_new.data.get(3, 10, 4).unwrap().id, 3);

    // Destination race: NOREPLACE never overwrites the published copy.
    let again_baseline: BTreeMap<(i32, i32), &[u8]> =
        BTreeMap::from([((0, 0), region00.as_slice())]);
    assert!(matches!(
        publish_full_copy(
            &source,
            &parent,
            OsStr::new(".stage-race"),
            OsStr::new("published-1"),
            &SaveBaseline {
                level_gzip: &source_level_bytes,
                regions: again_baseline,
            },
            &prepared.candidate,
        ),
        Err(PublishError::Io(_))
    ));
    assert_eq!(
        sha256_hex(&fs::read(published.join("level.dat")).unwrap()),
        sha256_hex(&published_level)
    );

    // Reopen snapshot: bare layout, markers, manifest, no level.dat_old.
    let reopen = prepare_reopen_snapshot(&published, &parent, "world-select-", 4242).unwrap();
    assert_eq!(
        reopen.directory.file_name().unwrap().to_string_lossy(),
        "world-select-4242"
    );
    assert!(
        reopen
            .directory
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("world-select-")
    );
    assert!(!reopen.directory.join("level.dat_old").exists());
    assert!(!reopen.directory.join("region").exists());
    assert_eq!(
        fs::read(reopen.directory.join(".world-input-copy")).unwrap(),
        b"WORLD-LOAD-001 copied inputs\n"
    );
    assert_eq!(
        fs::read(reopen.directory.join(".region-input-copy")).unwrap(),
        b"REGION-001 copied inputs\n"
    );
    assert_eq!(reopen.pins[0].name, "level.dat");
    let manifest = fs::read_to_string(reopen.directory.join(".preview-source-hashes.tsv")).unwrap();
    let expected_manifest = reopen
        .pins
        .iter()
        .map(|pin| format!("{}\t{}\t{}\n", pin.name, pin.size, pin.sha256))
        .collect::<String>();
    assert_eq!(manifest, expected_manifest);
    for pin in &reopen.pins {
        let bytes = fs::read(reopen.directory.join(&pin.name)).unwrap();
        assert_eq!(bytes.len() as u64, pin.size);
        assert_eq!(sha256_hex(&bytes), pin.sha256);
    }
    // Same stamp again refuses without touching the first snapshot.
    assert!(prepare_reopen_snapshot(&published, &parent, "world-select-", 4242).is_err());
    assert!(reopen.directory.join("level.dat").is_file());

    // Continue from the reopen snapshot: second edit + Health 18, publish a
    // new sibling; level.dat_old becomes the first published level.
    let reopen_level_bytes = fs::read(reopen.directory.join("level.dat")).unwrap();
    let reopen_region00 = fs::read(reopen.directory.join("r.0.0.mcr")).unwrap();
    let loaded_after = load_chunk_nbt(
        RegionFile::open(&reopen_region00, RegionLimits::default())
            .unwrap()
            .read_local(0, 0)
            .unwrap()
            .unwrap()
            .nbt,
        (0, 0),
        Limits::default(),
    )
    .unwrap();
    assert_eq!(loaded_after.data.get(3, 10, 4).unwrap().id, 3);
    let edit2 = [FullBlockEdit {
        x: 4,
        y: 10,
        z: 4,
        old_id: 1,
        new_id: 3,
        old_meta: 0,
        new_meta: 0,
    }];
    let mut live_after2 = loaded_after.data.clone();
    live_after2
        .set(
            4,
            10,
            4,
            BlockData {
                id: 3,
                ..Default::default()
            },
        )
        .unwrap();
    let works2 = [edit_work((0, 0), &loaded_after, &live_after2, &edit2)];
    let reopen_level_state = {
        let root = read_level_root(&reopen_level_bytes).unwrap();
        NativeLevelState::from_data_fields(level_data_fields(&root).unwrap()).unwrap()
    };
    let sources2: [FullRegionSource<'_>; 1] = [((0, 0), Some(&reopen_region00[..]))];
    let player2 = live_player(18);
    let prepared2 = prepare_full(
        &reopen_level_state,
        Some(&player2),
        &works2,
        &sources2,
        333,
        43,
    )
    .unwrap();
    let baseline2: BTreeMap<(i32, i32), &[u8]> =
        BTreeMap::from([((0, 0), reopen_region00.as_slice())]);
    // Publishing expects the native layout; normalize the bare reopen
    // snapshot exactly like the F6 path does before publishing.
    let normalized2 = temp.0.join("normalized-2");
    fs::create_dir_all(normalized2.join("region")).unwrap();
    fs::write(normalized2.join("level.dat"), &reopen_level_bytes).unwrap();
    fs::write(normalized2.join("region/r.0.0.mcr"), &reopen_region00).unwrap();
    let published2 = publish_full_copy(
        &normalized2,
        &parent,
        OsStr::new(".stage-2"),
        OsStr::new("published-2"),
        &SaveBaseline {
            level_gzip: &reopen_level_bytes,
            regions: baseline2,
        },
        &prepared2.candidate,
    )
    .unwrap();
    assert_eq!(
        sha256_hex(&fs::read(published2.join("level.dat_old")).unwrap()),
        sha256_hex(&reopen_level_bytes)
    );
    let chunk_final = load_slot(&published2, 0, 0, 0, 0);
    assert_eq!(chunk_final.data.get(3, 10, 4).unwrap().id, 3);
    assert_eq!(chunk_final.data.get(4, 10, 4).unwrap().id, 3);
    let root2 = read_level_root(&fs::read(published2.join("level.dat")).unwrap()).unwrap();
    let fields2 = level_data_fields(&root2).unwrap();
    let Tag::Compound(player2_fields) = compound_field(fields2, "Player").unwrap() else {
        panic!("Player compound");
    };
    assert!(player2_fields.contains(&("Health".into(), Tag::Short(18))));
    // First published copy and reopen snapshot untouched by continuation.
    assert_eq!(
        sha256_hex(&fs::read(published.join("level.dat")).unwrap()),
        sha256_hex(&published_level)
    );
    assert_eq!(
        fs::read(reopen.directory.join("r.0.0.mcr")).unwrap(),
        reopen_region00
    );
}
