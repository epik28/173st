//! Synthetic-only integration test: snapshot, compose, write the isolated copy,
//! then load it in a fresh process. This is not a production publishing API:
//! it assumes exclusive ownership of a newly created private temporary tree.
#![cfg(unix)]

use beta_core::{
    chunk::{BlockData, ChunkData},
    items::Inventory,
    nbt::{self, NamedTag, Tag, TagType},
    region::{RegionFile, RegionLimits},
    region_edit,
    world::{self, WorldLimits},
};
use beta_viewer::{
    player_inventory_save::PlayerSaveState,
    save_compositor::BlockIdEdit,
    save_snapshot::copy_world_snapshot,
    save_transaction::{self, ChunkChange, RegionChanges},
};
use flate2::{Compression, write::GzEncoder};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

struct Temporary(PathBuf);
impl Temporary {
    fn new() -> Self {
        for i in 0..100 {
            let path =
                std::env::temp_dir().join(format!("beta-save-restart-{}-{i}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("create isolated temporary directory: {e}"),
            }
        }
        panic!("no free temporary directory");
    }
}
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut out = GzEncoder::new(Vec::new(), Compression::default());
    out.write_all(bytes).unwrap();
    out.finish().unwrap()
}
fn level() -> NamedTag {
    NamedTag {
        name: String::new(),
        value: Tag::Compound(vec![(
            "Data".into(),
            Tag::Compound(vec![
                ("RandomSeed".into(), Tag::Long(123)),
                ("Player".into(), Tag::Compound(vec![])),
                ("Future".into(), Tag::String("retain".into())),
            ]),
        )]),
    }
}
fn source_chunk(chunk: &ChunkData, height: &[u8; 256]) -> Vec<u8> {
    let (blocks, data, block_light, sky_light) = chunk.raw_arrays();
    let array = |bytes: &[u8]| Tag::ByteArray(bytes.iter().map(|b| *b as i8).collect());
    let root = NamedTag {
        name: String::new(),
        value: Tag::Compound(vec![(
            "Level".into(),
            Tag::Compound(vec![
                ("xPos".into(), Tag::Int(0)),
                ("zPos".into(), Tag::Int(0)),
                ("Blocks".into(), array(blocks)),
                ("Data".into(), array(data)),
                ("BlockLight".into(), array(block_light)),
                ("SkyLight".into(), array(sky_light)),
                ("HeightMap".into(), array(height)),
                (
                    "Entities".into(),
                    Tag::List {
                        element_type: TagType::Compound,
                        values: vec![],
                    },
                ),
                (
                    "TileEntities".into(),
                    Tag::List {
                        element_type: TagType::Compound,
                        values: vec![],
                    },
                ),
            ]),
        )]),
    };
    nbt::write_named(&root, nbt::Limits::default()).unwrap()
}
fn load(path: &Path, expected_block: u8, health: Option<i16>) {
    let level = world::load_level_gzip(
        &fs::read(path.join("level.dat")).unwrap(),
        WorldLimits::default(),
    )
    .unwrap();
    assert_eq!(level.seed, 123);
    if let Some(health) = health {
        let Tag::Compound(player) = level.player.unwrap() else {
            panic!("player compound")
        };
        assert!(player.contains(&("Health".into(), Tag::Short(health))));
    }
    let region_bytes = fs::read(path.join("region/r.0.0.mcr")).unwrap();
    let region = RegionFile::open(&region_bytes, RegionLimits::default()).unwrap();
    let chunk = world::load_chunk_nbt(
        region.read_local(0, 0).unwrap().unwrap().nbt,
        (0, 0),
        nbt::Limits::default(),
    )
    .unwrap();
    assert_eq!(chunk.data.get(3, 10, 4).unwrap().id, expected_block);
}

#[test]
fn restart_child() {
    if let Some(path) = std::env::var_os("BETA_SAVE_TEST_PRIVATE_DIR") {
        load(Path::new(&path), 3, Some(17));
    }
}

#[test]
fn saves_only_new_copy_and_reloads_in_new_process() {
    let tmp = Temporary::new();
    let source = tmp.0.join("source");
    let dest = tmp.0.join("snapshot");
    fs::create_dir(&source).unwrap();
    fs::create_dir(source.join("region")).unwrap();
    let mut old = ChunkData::new();
    old.set(
        3,
        10,
        4,
        BlockData {
            id: 1,
            ..Default::default()
        },
    )
    .unwrap();
    let mut new = old.clone();
    new.set(
        3,
        10,
        4,
        BlockData {
            id: 3,
            ..Default::default()
        },
    )
    .unwrap();
    let mut height = [0; 256];
    height[(4 << 4) | 3] = 11;
    let chunk_nbt = source_chunk(&old, &height);
    let region =
        region_edit::replace_local(&vec![0; 8192], 0, 0, &chunk_nbt, 1, RegionLimits::default())
            .unwrap();
    let original_level = gzip(&nbt::write_named(&level(), nbt::Limits::default()).unwrap());
    fs::write(source.join("level.dat"), &original_level).unwrap();
    fs::write(source.join("region/r.0.0.mcr"), &region).unwrap();
    fs::write(source.join("untouched"), b"keep me").unwrap();
    copy_world_snapshot(&source, &dest).unwrap();
    let edits = [BlockIdEdit {
        x: 3,
        y: 10,
        z: 4,
        old_id: 1,
        new_id: 3,
    }];
    let changes = [ChunkChange {
        coords: (0, 0),
        source_nbt: &chunk_nbt,
        old: &old,
        new: &new,
        height: &height,
        edits: &edits,
        timestamp: 2,
    }];
    let player = PlayerSaveState {
        position: [1.0, 65.0, 2.0],
        health: 17,
        air: 300,
        fire: 0,
        inventory: Inventory::new(),
    };
    let result = save_transaction::prepare(
        &level(),
        &player,
        &[RegionChanges {
            region_coords: (0, 0),
            source: &region,
            chunks: &changes,
        }],
    )
    .unwrap();
    // Safe only because this private test tree has never been shared and is
    // removed on failure; this pair is not crash-atomic publication.
    fs::write(
        dest.join("level.dat"),
        gzip(&nbt::write_named(&result.level, nbt::Limits::default()).unwrap()),
    )
    .unwrap();
    fs::write(dest.join("region/r.0.0.mcr"), &result.regions[&(0, 0)]).unwrap();
    assert_eq!(fs::read(source.join("level.dat")).unwrap(), original_level);
    assert_eq!(fs::read(source.join("region/r.0.0.mcr")).unwrap(), region);
    assert_eq!(fs::read(dest.join("untouched")).unwrap(), b"keep me");
    load(&source, 1, None);
    let status = Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg("restart_child")
        .arg("--nocapture")
        .env("BETA_SAVE_TEST_PRIVATE_DIR", &dest)
        .status()
        .unwrap();
    assert!(status.success());
}
