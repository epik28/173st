//! CLIENT-UI-001-A02 integration pins against the frozen C01 fixtures.
//!
//! Builds one real disposable world (level.dat + 5x5 terrain chunks), takes a
//! loader snapshot of it, and proves the selected-world loader accepts it.
//! Also pins the Create World page geometry from `layout.tsv` and the folder
//! and seed policies from `world_create.tsv`. The fixtures are only read.

#[path = "../src/create_world_screen.rs"]
#[allow(dead_code)]
mod create_world_screen;
#[path = "../src/world_create.rs"]
#[allow(dead_code)]
mod world_create;

use beta_core::{
    items::Inventory,
    nbt::{Limits, NamedTag, Tag},
    region::{RegionFile, RegionLimits},
    save::{compound_field, level_data_fields, read_level_root},
    world::load_chunk_nbt,
};
use beta_viewer::{
    loader,
    player_inventory_save::PlayerSaveState,
    save_transaction::{NativeSaveMetadata, prepare_native},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use world_create::{
    CreateWorldRequest, REGION_MARKER, WORLD_MARKER, WorldOrigin, create_world, resolve_folder,
    resolve_seed, sanitize_folder, sanitize_folder_char, snapshot_created_world, validate_folder,
};

const NOW_MS: i64 = 1_700_000_000_000;

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/client_ui")
        .join(name);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

fn viewport(text: &str) -> (u32, u32) {
    let (width, height) = text.split_once('x').expect("WIDTHxHEIGHT");
    (width.parse().unwrap(), height.parse().unwrap())
}

struct Temp(PathBuf);

impl Temp {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "beta-world-create-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Sorted path -> bytes of every file below `root`; used to prove the created
/// world is never written after creation.
fn tree(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(root: &Path, path: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        let mut entries: Vec<_> = fs::read_dir(path)
            .unwrap()
            .map(|entry| entry.unwrap())
            .collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path).unwrap();
            if metadata.is_dir() {
                walk(root, &path, out);
            } else {
                assert!(metadata.is_file() && !metadata.file_type().is_symlink());
                out.push((
                    path.strip_prefix(root).unwrap().to_path_buf(),
                    fs::read(&path).unwrap(),
                ));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out
}

/// Local pinned client terrain atlas, resolved from `config/local.toml` the
/// same way the viewer does. `None` means the machine has no local copy, so
/// the loader check is skipped honestly instead of passing.
fn terrain_path() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = fs::read_to_string(root.join("config/local.toml")).ok()?;
    let mut in_paths = false;
    let mut reference = None;
    let mut is_directory = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_paths = line == "[paths]";
            continue;
        }
        if in_paths
            && let Some((key, value)) = line.split_once('=')
            && (key.trim() == "terrain_png" || key.trim() == "minecraft_reference")
        {
            reference = Some(value.trim().trim_matches('"').to_owned());
            if key.trim() == "terrain_png" {
                is_directory = false;
                break;
            }
            is_directory = true;
        }
    }
    let path = PathBuf::from(reference?);
    let path = if path.is_absolute() {
        path
    } else {
        root.join(path)
    };
    let path = if is_directory {
        path.join("terrain.png")
    } else {
        path
    };
    path.is_file().then_some(path)
}

#[test]
fn folder_sanitisation_matches_every_pinned_fp_row() {
    let document = fixture("world_create.tsv");
    let mut checked = 0;
    for line in document.lines() {
        let columns: Vec<&str> = line.split('\t').collect();
        match columns.first() {
            Some(&"fp_char") => {
                let codepoint: u32 = columns[2].parse().unwrap();
                let character = char::from_u32(codepoint).unwrap();
                assert_eq!(sanitize_folder_char(character), '_', "{line}");
                assert_eq!(
                    sanitize_folder(&format!("a{character}b")),
                    columns[4],
                    "{line}"
                );
                checked += 1;
            }
            Some(&"fp_combined") => {
                let combined = format!(
                    "a{}b",
                    world_create::FOLDER_REPLACEMENTS.iter().collect::<String>()
                );
                assert_eq!(
                    combined.chars().count(),
                    columns[1].parse::<usize>().unwrap()
                );
                assert_eq!(sanitize_folder(&combined), columns[2]);
                checked += 1;
            }
            Some(&"fp_blank") => {
                assert_eq!(resolve_folder("   ", |_| false).unwrap(), columns[2]);
                checked += 1;
            }
            Some(&"folder_collision") => {
                let existing: BTreeSet<&str> = if columns[1] == "-" {
                    BTreeSet::new()
                } else {
                    columns[1].split(',').collect()
                };
                assert_eq!(
                    resolve_folder(columns[2], |name| existing.contains(name)).unwrap(),
                    columns[3],
                    "{line}"
                );
                checked += 1;
            }
            _ => {}
        }
    }
    assert_eq!(checked, 15 + 1 + 1 + 4);
    // Rust-side safety net beyond native fp.b.
    assert!(resolve_folder(".", |_| false).is_err());
    assert!(resolve_folder("..", |_| true).is_err());
    assert!(validate_folder("").is_err());
    assert!(resolve_folder(&"a".repeat(65), |_| false).is_err());
}

#[test]
fn seed_resolution_matches_every_pinned_branch() {
    let document = fixture("world_create.tsv");
    let mut checked = 0;
    for line in document.lines() {
        let columns: Vec<&str> = line.split('\t').collect();
        if columns.first() != Some(&"seed") {
            continue;
        }
        let input = match columns[1] {
            "(empty)" => "",
            quoted => quoted.trim_matches('\''),
        };
        let mut random = beta_core::java_random::JavaRandom::new(42);
        let first_random = beta_core::java_random::JavaRandom::new(42).next_long();
        let value = resolve_seed(input, &mut random);
        match columns[2] {
            "random" => assert_eq!(value, first_random, "{line}"),
            resolved => assert_eq!(value, resolved.parse::<i64>().unwrap(), "{line}"),
        }
        checked += 1;
    }
    assert_eq!(checked, 7);
}

fn chunk_coordinates(world: &Path) -> BTreeSet<(i32, i32)> {
    let mut coordinates = BTreeSet::new();
    for entry in fs::read_dir(world.join("region")).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().into_string().unwrap();
        let stem = name.strip_suffix(".mcr").unwrap();
        let mut parts = stem.split('.');
        assert_eq!(parts.next(), Some("r"));
        let region_x: i32 = parts.next().unwrap().parse().unwrap();
        let region_z: i32 = parts.next().unwrap().parse().unwrap();
        assert_eq!(parts.next(), None);
        let bytes = fs::read(entry.path()).unwrap();
        let region = RegionFile::open(&bytes, RegionLimits::default()).unwrap();
        for local_x in 0..32_u8 {
            for local_z in 0..32_u8 {
                if let Some(record) = region.read_local(local_x, local_z).unwrap() {
                    let x = region_x * 32 + i32::from(local_x);
                    let z = region_z * 32 + i32::from(local_z);
                    let loaded = load_chunk_nbt(record.nbt, (x, z), Limits::default()).unwrap();
                    assert!(!loaded.terrain_populated, "no population");
                    assert!(loaded.entities.is_empty(), "no entities");
                    assert!(loaded.tile_entities.is_empty(), "no tile entities");
                    assert!(coordinates.insert((x, z)), "duplicate chunk ({x},{z})");
                }
            }
        }
    }
    coordinates
}

#[test]
fn created_world_round_trips_through_the_selected_world_loader() {
    let temp = Temp::new("round-trip");
    let created_root = temp.path().join("created");
    fs::create_dir_all(&created_root).unwrap();
    let world = create_world(CreateWorldRequest {
        root: &created_root,
        folder: "Test World",
        level_name: "Test World",
        seed: 1234,
        now_ms: NOW_MS,
    })
    .unwrap();

    // level.dat: native Data field set and the mx/ei version stamp.
    let level_bytes = fs::read(world.directory.join("level.dat")).unwrap();
    assert_eq!(&level_bytes[..2], [0x1f, 0x8b], "gzip level.dat");
    let root = read_level_root(&level_bytes).unwrap();
    let data = level_data_fields(&root).unwrap();
    let field = |name| compound_field(data, name).unwrap();
    assert!(matches!(field("RandomSeed"), Tag::Long(1234)));
    assert!(matches!(field("SpawnX"), Tag::Int(x) if *x == world.spawn[0]));
    assert!(matches!(field("SpawnY"), Tag::Int(y) if *y == world.spawn[1]));
    assert!(matches!(field("SpawnZ"), Tag::Int(z) if *z == world.spawn[2]));
    assert!(matches!(field("Time"), Tag::Long(0)));
    assert!(
        matches!(field("SizeOnDisk"), Tag::Long(size) if *size == world.size_on_disk && *size > 0)
    );
    assert!(matches!(field("LastPlayed"), Tag::Long(NOW_MS)));
    assert!(matches!(field("LevelName"), Tag::String(name) if name == "Test World"));
    assert!(matches!(field("version"), Tag::Int(19132)));
    assert!(matches!(field("rainTime"), Tag::Int(0)));
    assert!(matches!(field("raining"), Tag::Byte(0)));
    assert!(matches!(field("thunderTime"), Tag::Int(0)));
    assert!(matches!(field("thundering"), Tag::Byte(0)));
    // Bounded scope: the loader runtime owns the player, nothing is staged.
    assert!(compound_field(data, "Player").is_err());
    assert!(world.directory.join("data").is_dir());
    assert_eq!(
        fs::metadata(world.directory.join("session.lock"))
            .unwrap()
            .len(),
        8
    );
    assert!(!world.directory.join("level.dat_new").exists());

    // Exactly the spawn-centered 5x5 chunks, without population, entities or
    // tile entities.
    let coordinates = chunk_coordinates(&world.directory);
    let spawn_chunk = (world.spawn[0].div_euclid(16), world.spawn[2].div_euclid(16));
    let expected: BTreeSet<(i32, i32)> = (-2..=2)
        .flat_map(|dz| (-2..=2).map(move |dx| (spawn_chunk.0 + dx, spawn_chunk.1 + dz)))
        .collect();
    assert_eq!(coordinates.len(), 25);
    assert_eq!(coordinates, expected);
    assert_eq!(world.chunks.len(), 25);

    // Snapshot: selected-world markers and manifest, only level.dat + regions.
    let before = tree(&world.directory);
    let snapshot = snapshot_created_world(&world, &created_root, 77).unwrap();
    assert_eq!(snapshot.directory.file_name().unwrap(), "world-create-77");
    assert_eq!(
        fs::read_to_string(snapshot.directory.join(".world-input-copy")).unwrap(),
        WORLD_MARKER
    );
    assert_eq!(
        fs::read_to_string(snapshot.directory.join(".region-input-copy")).unwrap(),
        REGION_MARKER
    );
    let manifest: String = snapshot
        .pins
        .iter()
        .map(|pin| format!("{}\t{}\t{}\n", pin.name, pin.size, pin.sha256))
        .collect();
    assert_eq!(
        fs::read_to_string(snapshot.directory.join(".preview-source-hashes.tsv")).unwrap(),
        manifest
    );
    assert!(snapshot.pins.iter().any(|pin| pin.name == "level.dat"));
    assert!(snapshot.pins.iter().any(|pin| pin.name.starts_with("r.")));
    let mut names: Vec<String> = fs::read_dir(&snapshot.directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    let mut expected_names = vec![
        ".preview-source-hashes.tsv".to_owned(),
        ".region-input-copy".to_owned(),
        ".world-input-copy".to_owned(),
    ];
    expected_names.extend(snapshot.pins.iter().map(|pin| pin.name.clone()));
    expected_names.sort();
    assert_eq!(names, expected_names);
    // Snapshotting never writes the created world.
    assert_eq!(tree(&world.directory), before);

    // The existing selected-world loader accepts the created snapshot.
    match terrain_path() {
        Some(terrain) => {
            let pins: Vec<_> = snapshot
                .pins
                .iter()
                .map(|pin| loader::PreviewSourcePin {
                    name: pin.name.clone(),
                    size: pin.size as usize,
                    sha256: pin.sha256.clone(),
                })
                .collect();
            let (_scene, metadata, chunks, _mappings) =
                loader::load_scene_for_selected_world_with_edit_data(
                    &snapshot.directory,
                    &terrain,
                    &pins,
                )
                .expect("loader accepts the created snapshot");
            assert_eq!(metadata.spawn, world.spawn);
            assert_eq!(metadata.seed, 1234);
            assert_eq!(metadata.version, 19132);
            assert_eq!(chunks.len(), 25);
            // Loading is read-only for the created world as well.
            assert_eq!(tree(&world.directory), before);
        }
        None => eprintln!("skip loader check: no local pinned terrain.png"),
    }
}

#[test]
fn existing_or_unsafe_folders_are_rejected_before_generation() {
    let temp = Temp::new("reject");
    let root = temp.path();
    fs::create_dir(root.join("Taken")).unwrap();
    fn request<'a>(root: &'a Path, folder: &'a str) -> CreateWorldRequest<'a> {
        CreateWorldRequest {
            root,
            folder,
            level_name: "x",
            seed: 1,
            now_ms: NOW_MS,
        }
    }
    assert!(matches!(
        create_world(request(root, "Taken")),
        Err(world_create::CreateError::AlreadyExists(_))
    ));
    assert!(matches!(
        create_world(request(root, "../escape")),
        Err(world_create::CreateError::UnsafeFolder(_))
    ));
    assert!(!root.join("../escape").exists());
    assert!(matches!(
        create_world(request(root, "..")),
        Err(world_create::CreateError::UnsafeFolder(_))
    ));
}

#[test]
fn create_world_page_layout_ids_and_actions_match_the_pinned_rows() {
    let document = fixture("layout.tsv");
    let mut counts = BTreeMap::new();
    for line in document.lines() {
        let columns: Vec<&str> = line.split('\t').collect();
        match columns.first() {
            Some(&"world_create") => {
                let (width, height) = viewport(columns[1]);
                let index: usize = columns[2].parse().unwrap();
                let button = create_world_screen::buttons(width, height)[index];
                assert_eq!(button.id, columns[4].parse::<u32>().unwrap(), "{line}");
                assert_eq!(button.x, columns[5].parse::<f32>().unwrap(), "{line}");
                assert_eq!(button.y, columns[6].parse::<f32>().unwrap(), "{line}");
                assert_eq!(button.width, columns[7].parse::<f32>().unwrap(), "{line}");
                assert_eq!(button.height, columns[8].parse::<f32>().unwrap(), "{line}");
                assert_eq!(button.label, columns[12], "{line}");
                assert_eq!(columns[13], "native", "{line}");
                *counts.entry("button").or_insert(0) += 1;
            }
            Some(&"world_create_field") => {
                let (width, height) = viewport(columns[1]);
                let field = match columns[2] {
                    "name" => create_world_screen::Field::Name,
                    "seed" => create_world_screen::Field::Seed,
                    other => panic!("unexpected field {other}"),
                };
                let widget = create_world_screen::fields(width, height)
                    .into_iter()
                    .find(|widget| widget.field == field)
                    .unwrap();
                assert_eq!(widget.x, columns[3].parse::<f32>().unwrap(), "{line}");
                assert_eq!(widget.y, columns[4].parse::<f32>().unwrap(), "{line}");
                assert_eq!(widget.width, columns[5].parse::<f32>().unwrap(), "{line}");
                assert_eq!(widget.height, columns[6].parse::<f32>().unwrap(), "{line}");
                assert_eq!(
                    widget.max_length,
                    columns[7].parse::<usize>().unwrap(),
                    "{line}"
                );
                let state = create_world_screen::CreateWorldState::new();
                let text = match field {
                    create_world_screen::Field::Name => state.name.text(),
                    create_world_screen::Field::Seed => state.seed.text(),
                };
                assert_eq!(text, columns[8], "{line}");
                assert_eq!(columns[9], "native", "{line}");
                *counts.entry("field").or_insert(0) += 1;
            }
            Some(&"world_create_text") => {
                let expected = match columns[2] {
                    "title" => create_world_screen::TITLE.to_owned(),
                    "name_label" => create_world_screen::NAME_LABEL.to_owned(),
                    "folder_prefix" => create_world_screen::FOLDER_PREFIX.to_owned(),
                    "seed_label" => create_world_screen::SEED_LABEL.to_owned(),
                    "seed_info" => create_world_screen::SEED_INFO.to_owned(),
                    "folder_value" => {
                        let state = create_world_screen::CreateWorldState::new();
                        resolve_folder(state.name.text(), |_| false).unwrap()
                    }
                    other => panic!("unexpected text role {other}"),
                };
                // The native row is `world_create_text <viewport> <role> <key> <text>`;
                // the viewer renders the resolved text, so compare with the last column.
                assert_eq!(expected, columns[4], "{line}");
                *counts.entry("text").or_insert(0) += 1;
            }
            Some(&"world_create_anchor") => {
                let (width, height) = viewport(columns[1]);
                let anchors = create_world_screen::anchors(width, height);
                let anchor = match columns[2] {
                    "title" => anchors.title,
                    "name_label" => anchors.name_label,
                    "folder_label" => anchors.folder_label,
                    "seed_label" => anchors.seed_label,
                    "seed_info" => anchors.seed_info,
                    other => panic!("unexpected anchor {other}"),
                };
                assert_eq!(
                    anchor,
                    [columns[3].parse().unwrap(), columns[4].parse().unwrap()],
                    "{line}"
                );
                *counts.entry("anchor").or_insert(0) += 1;
            }
            _ => {}
        }
    }
    assert_eq!(counts.get("button"), Some(&6));
    assert_eq!(counts.get("field"), Some(&6));
    assert_eq!(counts.get("text"), Some(&18));
    assert_eq!(counts.get("anchor"), Some(&15));

    // Click/edit behavior of the page.
    let mut state = create_world_screen::CreateWorldState::new();
    let cancel = create_world_screen::buttons(320, 240)[1];
    assert_eq!(
        create_world_screen::click(&mut state, 320, 240, cancel.x + 1.0, cancel.y + 1.0),
        create_world_screen::Action::Cancel
    );
    assert_eq!(
        create_world_screen::transition(create_world_screen::Action::Cancel),
        create_world_screen::PageTransition::BackToWorldList
    );
    let create = create_world_screen::buttons(320, 240)[0];
    assert_eq!(
        create_world_screen::click(&mut state, 320, 240, create.x + 1.0, create.y + 1.0),
        create_world_screen::Action::Create
    );
    let seed = create_world_screen::fields(320, 240)[1];
    assert_eq!(
        create_world_screen::click(&mut state, 320, 240, seed.x + 1.0, seed.y + 1.0),
        create_world_screen::Action::Focus(create_world_screen::Field::Seed)
    );
    for _ in 0..40 {
        assert!(state.type_char('s'));
    }
    assert_eq!(state.seed.text().len(), 40);
    assert!(state.backspace());
    assert_eq!(state.seed.text().len(), 39);
}

#[test]
fn created_origin_save_accepts_its_snapshot_and_stages_the_player() {
    assert!(WorldOrigin::Created.accepts_snapshot("world-create-1"));
    assert!(!WorldOrigin::Created.accepts_snapshot("world-select-1"));
    assert!(WorldOrigin::Selected.accepts_snapshot("world-select-1"));
    assert!(!WorldOrigin::Selected.accepts_snapshot("world-create-1"));

    // The created level has no Player; the save origin supplies the empty
    // compound and the accepted bounded writer fills it.
    let root = NamedTag {
        name: String::new(),
        value: Tag::Compound(vec![(
            "Data".into(),
            Tag::Compound(vec![
                ("RandomSeed".into(), Tag::Long(9)),
                ("Time".into(), Tag::Long(6000)),
                ("SizeOnDisk".into(), Tag::Long(4096)),
                ("SpawnX".into(), Tag::Int(0)),
                ("SpawnY".into(), Tag::Int(64)),
                ("SpawnZ".into(), Tag::Int(0)),
            ]),
        )]),
    };
    let with_player = world_create::ensure_player_compound(&root).unwrap();
    let data = level_data_fields(&with_player).unwrap();
    assert!(
        matches!(compound_field(data, "Player"), Ok(Tag::Compound(fields)) if fields.is_empty())
    );

    let state = PlayerSaveState {
        position: [1.5, 66.62, -2.5],
        health: 20,
        air: 300,
        fire: -20,
        inventory: Inventory::new(),
    };
    let prepared = prepare_native(
        &with_player,
        Some(&state),
        &[],
        Some(NativeSaveMetadata {
            now_ms: 999,
            source_size_on_disk: 4096,
        }),
    )
    .unwrap();
    let data = level_data_fields(&prepared.candidate.level).unwrap();
    assert!(matches!(
        compound_field(data, "version"),
        Ok(Tag::Int(19132))
    ));
    assert!(matches!(
        compound_field(data, "LastPlayed"),
        Ok(Tag::Long(999))
    ));
    assert!(matches!(
        compound_field(data, "SizeOnDisk"),
        Ok(Tag::Long(4096))
    ));
    assert!(matches!(compound_field(data, "Time"), Ok(Tag::Long(6000))));
    let Tag::Compound(player) = compound_field(data, "Player").unwrap() else {
        panic!("player compound")
    };
    let Tag::List { values, .. } = compound_field(player, "Pos").unwrap() else {
        panic!("Pos list")
    };
    assert_eq!(values.len(), 3);
    assert_eq!(values[1], Tag::Double(66.62));
}
