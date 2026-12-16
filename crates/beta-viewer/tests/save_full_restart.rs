//! SAVE-002 reopen/continue restart test: a full publish, a
//! loader-compatible reopen snapshot, a continuation publish from it, and a
//! fresh-process reload of the continued world. Synthetic worlds only.
#![cfg(target_os = "linux")]

use beta_core::{
    chunk::{BlockData, ChunkData},
    height_map::scan_chunk_height_map,
    items::{Inventory, ItemStack},
    light::opacity_level,
    nbt::{Limits, Tag},
    region::{RegionFile, RegionLimits},
    region_edit::NativeRegionTransaction,
    save::{
        NativeChunkState, NativeLevelState, compound_field, level_data_fields, native_chunk_nbt,
        native_level_gzip, read_level_root,
    },
    world::{LoadedChunk, load_chunk_nbt},
};
use beta_viewer::{
    player_full_save::ViewerLivePlayer,
    save_compositor::FullBlockEdit,
    save_publish::{SaveBaseline, prepare_reopen_snapshot, publish_full_copy},
    save_transaction::{FullChunkWork, FullRegionSource, prepare_full},
};
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs,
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
                "beta-viewer-save-full-restart-{}-{n}",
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

fn make_loaded(coords: (i32, i32)) -> LoadedChunk {
    let mut table = [0_u8; 256];
    for (index, slot) in table.iter_mut().enumerate() {
        *slot = opacity_level(index as u8);
    }
    let mut data = ChunkData::new();
    for x in [3_u8, 4] {
        data.set(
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
    let (height, _) = scan_chunk_height_map(data.raw_arrays().0, &table).unwrap();
    let entity = Tag::Compound(vec![("id".into(), Tag::String("Sheep".into()))]);
    let state = NativeChunkState {
        x: coords.0,
        z: coords.1,
        last_update: 99,
        terrain_populated: true,
        data: &data,
        height_map: &height,
        entities: &[entity],
        tile_entities: &[],
    };
    load_chunk_nbt(native_chunk_nbt(&state).unwrap(), coords, Limits::default()).unwrap()
}

fn level_state() -> NativeLevelState {
    NativeLevelState {
        random_seed: 7,
        spawn: [0, 64, 0],
        time: 500,
        size_on_disk: 999,
        last_played: 1,
        level_name: "Restart".into(),
        version: 19132,
        rain_time: 0,
        raining: false,
        thunder_time: 0,
        thundering: false,
    }
}

fn player(health: i32) -> beta_core::save::NativePlayerState {
    let mut inventory = Inventory::new();
    inventory
        .set_slot(1, Some(ItemStack::new(3, 2, 0).unwrap()))
        .unwrap();
    ViewerLivePlayer {
        saved_pos: [8.0, 66.0, 8.0],
        motion: [0.0, 0.0, 0.0],
        rotation: [10.0, 0.0],
        fall_distance: 0.0,
        fire: 0,
        air: 300,
        on_ground: true,
        health,
        hurt_time: 0,
        death_time: 0,
        attack_time: 0,
        inventory,
        armor_stacks: vec![],
        dimension: 0,
        sleeping: false,
        sleep_timer: 0,
        spawn: Some([0, 64, 0]),
    }
    .native_state()
    .unwrap()
}

fn work<'a>(
    source: &'a LoadedChunk,
    live: &'a ChunkData,
    edits: &'a [FullBlockEdit],
) -> FullChunkWork<'a> {
    FullChunkWork {
        coords: (source.x, source.z),
        source,
        live,
        edits,
        save_state: beta_core::save::NativeChunkSaveState {
            dirty: !edits.is_empty(),
            entity_dirty: !source.entities.is_empty(),
            last_save: 500,
            save_disabled: false,
        },
    }
}

fn check_dir(dir: &Path, expected_health: i16, second_block: bool) {
    let level_bytes = fs::read(dir.join("level.dat")).unwrap();
    let root = read_level_root(&level_bytes).unwrap();
    let fields = level_data_fields(&root).unwrap();
    let Tag::Compound(player_fields) = compound_field(fields, "Player").unwrap() else {
        panic!("Player compound");
    };
    assert!(player_fields.contains(&("Health".into(), Tag::Short(expected_health))));
    let region_path = if dir.join("region/r.0.0.mcr").is_file() {
        dir.join("region/r.0.0.mcr")
    } else {
        dir.join("r.0.0.mcr")
    };
    let region_bytes = fs::read(&region_path).unwrap();
    let region = RegionFile::open(&region_bytes, RegionLimits::default()).unwrap();
    let chunk = load_chunk_nbt(
        region.read_local(0, 0).unwrap().unwrap().nbt,
        (0, 0),
        Limits::default(),
    )
    .unwrap();
    assert_eq!(chunk.data.get(3, 10, 4).unwrap().id, 3);
    if second_block {
        assert_eq!(chunk.data.get(4, 10, 4).unwrap().id, 3);
    }
    assert_eq!(chunk.entities.len(), 1);
}

#[test]
fn restart_child() {
    if let Some(path) = std::env::var_os("BETA_SAVE_FULL_RESTART_DIR") {
        check_dir(Path::new(&path), 18, true);
    }
}

#[test]
fn publishes_reopens_continues_and_restarts_in_fresh_process() {
    let temp = Temp::new();
    let source = temp.0.join("source");
    let parent = temp.0.join("parent");
    fs::create_dir(&source).unwrap();
    fs::create_dir(source.join("region")).unwrap();
    fs::create_dir(&parent).unwrap();
    let loaded = make_loaded((0, 0));
    let mut transaction = NativeRegionTransaction::new();
    transaction
        .save_chunk(0, 0, &loaded.raw_nbt, 5, RegionLimits::default())
        .unwrap();
    let region = transaction.get(0, 0).unwrap().bytes().to_vec();
    let level_bytes = native_level_gzip(&level_state(), None).unwrap();
    fs::write(source.join("level.dat"), &level_bytes).unwrap();
    fs::write(source.join("region/r.0.0.mcr"), &region).unwrap();

    let edit = [FullBlockEdit {
        x: 3,
        y: 10,
        z: 4,
        old_id: 1,
        new_id: 3,
        old_meta: 0,
        new_meta: 0,
    }];
    let mut live = loaded.data.clone();
    live.set(
        3,
        10,
        4,
        BlockData {
            id: 3,
            ..Default::default()
        },
    )
    .unwrap();
    let works = [work(&loaded, &live, &edit)];
    let sources: [FullRegionSource<'_>; 1] = [((0, 0), Some(&region[..]))];
    let prepared = prepare_full(
        &level_state(),
        Some(&player(17)),
        &works,
        &sources,
        1000,
        42,
    )
    .unwrap();
    let published = publish_full_copy(
        &source,
        &parent,
        OsStr::new(".stage-1"),
        OsStr::new("published-1"),
        &SaveBaseline {
            level_gzip: &level_bytes,
            regions: BTreeMap::from([((0, 0), region.as_slice())]),
        },
        &prepared.candidate,
    )
    .unwrap();
    check_dir(&published, 17, false);
    assert!(published.join("level.dat_old").is_file());

    // Quit + reopen: loader-compatible snapshot, then continue in a fresh
    // session (normalized back to native layout for publishing).
    let reopen = prepare_reopen_snapshot(&published, &parent, "world-create-", 777).unwrap();
    check_dir(&reopen.directory, 17, false);
    let reopen_level = fs::read(reopen.directory.join("level.dat")).unwrap();
    let reopen_region = fs::read(reopen.directory.join("r.0.0.mcr")).unwrap();
    let loaded2 = load_chunk_nbt(
        RegionFile::open(&reopen_region, RegionLimits::default())
            .unwrap()
            .read_local(0, 0)
            .unwrap()
            .unwrap()
            .nbt,
        (0, 0),
        Limits::default(),
    )
    .unwrap();
    let normalized = temp.0.join("normalized");
    fs::create_dir_all(normalized.join("region")).unwrap();
    fs::write(normalized.join("level.dat"), &reopen_level).unwrap();
    fs::write(normalized.join("region/r.0.0.mcr"), &reopen_region).unwrap();
    let level2_state = {
        let root = read_level_root(&reopen_level).unwrap();
        NativeLevelState::from_data_fields(level_data_fields(&root).unwrap()).unwrap()
    };
    let edit2 = [FullBlockEdit {
        x: 4,
        y: 10,
        z: 4,
        old_id: 1,
        new_id: 3,
        old_meta: 0,
        new_meta: 0,
    }];
    let mut live2 = loaded2.data.clone();
    live2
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
    let works2 = [work(&loaded2, &live2, &edit2)];
    let sources2: [FullRegionSource<'_>; 1] = [((0, 0), Some(&reopen_region[..]))];
    let prepared2 = prepare_full(
        &level2_state,
        Some(&player(18)),
        &works2,
        &sources2,
        2000,
        43,
    )
    .unwrap();
    let published2 = publish_full_copy(
        &normalized,
        &parent,
        OsStr::new(".stage-2"),
        OsStr::new("published-2"),
        &SaveBaseline {
            level_gzip: &reopen_level,
            regions: BTreeMap::from([((0, 0), reopen_region.as_slice())]),
        },
        &prepared2.candidate,
    )
    .unwrap();
    check_dir(&published2, 18, true);

    let status = Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg("restart_child")
        .arg("--nocapture")
        .env("BETA_SAVE_FULL_RESTART_DIR", &published2)
        .status()
        .unwrap();
    assert!(status.success(), "fresh-process reload of continued world");
}
