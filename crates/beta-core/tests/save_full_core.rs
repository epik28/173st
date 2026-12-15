//! SAVE-002-A01 unit tests for the full save primitives.
//!
//! These tests are component evidence, not acceptance: the canonical parity
//! proof is the pinned native corpus (`tests/fixtures/save-full/`).

use beta_core::chunk::{BlockData, ChunkData};
use beta_core::height_map::{apply_height_after_block_edit, scan_chunk_height_map};
use beta_core::nbt::{self, Limits, NamedTag, Tag, TagType};
use beta_core::region::{RegionFile, RegionLimits};
use beta_core::region_edit::{NativeAllocation, NativeRegionState, NativeRegionTransaction};
use beta_core::save::{
    NativeChunkSaveState, NativeChunkState, NativeInventoryStack, NativeLevelState,
    NativePlayerState, NativeQuitCall, chunk_projection, chunks_projection, last_played_status,
    level_dat_old_status, level_data_fields, level_known_sha256, native_chunk_nbt,
    native_chunk_needs_save, native_chunk_root, native_level_gzip, native_list, native_player_tag,
    native_quit_plan, new_region_status, player_nbt_sha256, read_level_root, regions_projection,
    sha256_hex, size_on_disk_status, size_on_disk_with_allocation, tag_canon,
    with_native_chunk_fields,
};

fn parsed(bytes: &[u8]) -> NamedTag {
    let (root, consumed) = nbt::read_named(bytes, Limits::default()).unwrap();
    assert_eq!(consumed, bytes.len());
    root
}

fn level_fields(root: &NamedTag) -> &[(String, Tag)] {
    let Tag::Compound(fields) = &root.value else {
        panic!("root compound")
    };
    let level = fields.iter().find(|(name, _)| name == "Level").unwrap();
    let Tag::Compound(fields) = &level.1 else {
        panic!("Level compound")
    };
    fields
}

fn field<'a>(fields: &'a [(String, Tag)], name: &str) -> &'a Tag {
    &fields.iter().find(|(key, _)| key == name).unwrap().1
}

fn names(fields: &[(String, Tag)]) -> Vec<&str> {
    fields.iter().map(|(name, _)| name.as_str()).collect()
}

fn opacity_table() -> [u8; 256] {
    let mut table = [0_u8; 256];
    table[1] = 255; // stone
    table[3] = 255; // dirt
    table[8] = 3; // water
    table[18] = 1; // leaves
    table[54] = 255; // chest
    table
}

fn blocks_with(edits: &[(usize, usize, usize, u8)]) -> Vec<u8> {
    let mut blocks = vec![0; beta_core::chunk::BLOCKS_LEN];
    for &(x, y, z, id) in edits {
        blocks[(x << 11) | (z << 7) | y] = id;
    }
    blocks
}

fn chunk_with_pattern() -> ChunkData {
    ChunkData::from_raw(
        (0..beta_core::chunk::BLOCKS_LEN)
            .map(|value| (value % 251) as u8)
            .collect(),
        (0..beta_core::chunk::NIBBLES_LEN)
            .map(|value| (value as u8).wrapping_mul(3))
            .collect(),
        (0..beta_core::chunk::NIBBLES_LEN)
            .map(|value| (value as u8).wrapping_mul(5))
            .collect(),
        (0..beta_core::chunk::NIBBLES_LEN)
            .map(|value| (value as u8).wrapping_mul(7))
            .collect(),
    )
    .unwrap()
}

fn corpus_player_state() -> NativePlayerState {
    NativePlayerState {
        pos: [
            f64::from_bits(0xc022_0000_0000_0000),
            f64::from_bits(0x4050_a7ae_1480_0000),
            f64::from_bits(0xc014_0000_0000_0000),
        ],
        motion: [
            f64::from_bits(0xbfc0_0000_0000_0000),
            f64::from_bits(0xbfd0_0000_0000_0000),
            f64::from_bits(0x3fb0_0000_0000_0000),
        ],
        rotation: [f32::from_bits(0x4236_0000), f32::from_bits(0xc144_0000)],
        fall_distance: f32::from_bits(0x3fc0_0000),
        fire: -80,
        air: 321,
        on_ground: true,
        health: 17,
        hurt_time: 3,
        death_time: 0,
        attack_time: 2,
        inventory: vec![
            NativeInventoryStack {
                slot: 0,
                id: 1,
                count: 5,
                damage: 0,
            },
            NativeInventoryStack {
                slot: 35,
                id: 17,
                count: 2,
                damage: 3,
            },
            NativeInventoryStack {
                slot: 100,
                id: 298,
                count: 1,
                damage: 7,
            },
            NativeInventoryStack {
                slot: 103,
                id: 314,
                count: 1,
                damage: 0,
            },
        ],
        dimension: 0,
        sleeping: false,
        sleep_timer: 0,
        spawn: Some([10, 65, 20]),
    }
}

fn corpus_both_state() -> NativePlayerState {
    NativePlayerState {
        pos: [
            f64::from_bits(0x401e_0000_0000_0000),
            f64::from_bits(0x4050_67ae_1480_0000),
            f64::from_bits(0x400a_0000_0000_0000),
        ],
        motion: [0.0; 3],
        rotation: [f32::from_bits(0xc2b4_0000), f32::from_bits(0x41f0_0000)],
        fall_distance: 0.0,
        fire: 0,
        air: 300,
        on_ground: false,
        health: 20,
        hurt_time: 0,
        death_time: 0,
        attack_time: 0,
        inventory: vec![
            NativeInventoryStack {
                slot: 9,
                id: 35,
                count: 3,
                damage: 0,
            },
            NativeInventoryStack {
                slot: 101,
                id: 307,
                count: 1,
                damage: 0,
            },
        ],
        dimension: 0,
        sleeping: true,
        sleep_timer: 42,
        spawn: None,
    }
}

fn source_level() -> NativeLevelState {
    NativeLevelState {
        random_seed: 42,
        spawn: [-9, 64, -5],
        time: 1437,
        size_on_disk: 3_407_872,
        last_played: 1_794_161_159_069,
        level_name: "New World".to_owned(),
        version: 19132,
        rain_time: 45738,
        raining: false,
        thunder_time: 57467,
        thundering: false,
    }
}

const NATIVE_PLAYER_ORDER: [&str; 18] = [
    "Motion",
    "SleepTimer",
    "SpawnY",
    "Health",
    "SpawnZ",
    "SpawnX",
    "Air",
    "OnGround",
    "Dimension",
    "Rotation",
    "FallDistance",
    "Sleeping",
    "Pos",
    "DeathTime",
    "Fire",
    "HurtTime",
    "AttackTime",
    "Inventory",
];

const NATIVE_BOTH_ORDER: [&str; 15] = [
    "Motion",
    "SleepTimer",
    "Health",
    "Air",
    "OnGround",
    "Dimension",
    "Rotation",
    "FallDistance",
    "Sleeping",
    "Pos",
    "DeathTime",
    "Fire",
    "HurtTime",
    "AttackTime",
    "Inventory",
];

const NATIVE_LEVEL_ORDER: [&str; 11] = [
    "zPos",
    "Blocks",
    "SkyLight",
    "HeightMap",
    "LastUpdate",
    "BlockLight",
    "Data",
    "xPos",
    "TerrainPopulated",
    "TileEntities",
    "Entities",
];

#[test]
fn player_writer_matches_the_pinned_native_bytes() {
    let player = corpus_player_state();
    assert_eq!(
        player_nbt_sha256(&player).unwrap(),
        "5bb27ead395e9863ecbf3fafff819d81503913b092584de9d61f21f26e3394a2"
    );
    let bytes = beta_core::save::native_player_nbt(&player).unwrap();
    let root = parsed(&bytes);
    assert_eq!(root.name, "Player");
    let Tag::Compound(fields) = &root.value else {
        panic!("Player compound")
    };
    assert_eq!(names(fields), NATIVE_PLAYER_ORDER);
    assert!(fields.iter().all(|(name, _)| name != "Score"));
    assert_eq!(
        field(fields, "Pos"),
        &Tag::List {
            element_type: TagType::Double,
            values: player.pos.into_iter().map(Tag::Double).collect(),
        }
    );
    assert_eq!(
        field(fields, "Rotation"),
        &Tag::List {
            element_type: TagType::Float,
            values: player.rotation.into_iter().map(Tag::Float).collect(),
        }
    );
    assert_eq!(field(fields, "Fire"), &Tag::Short(-80));
    assert_eq!(field(fields, "OnGround"), &Tag::Byte(1));
    assert_eq!(field(fields, "Sleeping"), &Tag::Byte(0));
    assert_eq!(field(fields, "SpawnX"), &Tag::Int(10));
    let Tag::List {
        element_type,
        values,
    } = field(fields, "Inventory")
    else {
        panic!("Inventory list")
    };
    assert_eq!(*element_type, TagType::Compound);
    assert_eq!(values.len(), 4);
    let Tag::Compound(stack) = &values[0] else {
        panic!("stack compound")
    };
    assert_eq!(names(stack), ["Slot", "id", "Count", "Damage"]);

    let both = corpus_both_state();
    assert_eq!(
        player_nbt_sha256(&both).unwrap(),
        "ef5aba904eb8ac3d0ad939d68333971efcb3968c4a8f5db679c3bf42a46c6f7a"
    );
    let root = parsed(&beta_core::save::native_player_nbt(&both).unwrap());
    let Tag::Compound(fields) = &root.value else {
        panic!("Player compound")
    };
    assert_eq!(names(fields), NATIVE_BOTH_ORDER);
    assert!(fields.iter().all(|(name, _)| name != "SpawnX"));
    assert_eq!(field(fields, "SleepTimer"), &Tag::Short(42));
}

#[test]
fn inventory_narrowing_reproduces_native_int_casts() {
    let mut player = corpus_player_state();
    player.inventory = vec![NativeInventoryStack {
        slot: 100,
        id: 0x1_0001,
        count: 200,
        damage: 70000,
    }];
    let root = parsed(&beta_core::save::native_player_nbt(&player).unwrap());
    let Tag::Compound(fields) = &root.value else {
        panic!("Player compound")
    };
    let Tag::List { values, .. } = field(fields, "Inventory") else {
        panic!("Inventory list")
    };
    let Tag::Compound(stack) = &values[0] else {
        panic!("stack compound")
    };
    assert_eq!(field(stack, "Slot"), &Tag::Byte(100));
    // i32 -> i16: 0x10001 wraps to 1; 70000 wraps to 4464.
    assert_eq!(field(stack, "id"), &Tag::Short(1));
    // i32 -> i8: 200 wraps to -56.
    assert_eq!(field(stack, "Count"), &Tag::Byte(-56));
    assert_eq!(field(stack, "Damage"), &Tag::Short(4464));
}

#[test]
fn level_writer_matches_the_pinned_native_level_known_hashes() {
    let level = source_level();
    let Tag::Compound(data) = level.data_tag(None) else {
        panic!("Data compound")
    };
    assert_eq!(
        level_known_sha256(&data).unwrap(),
        "3438031c4bdb7c0f8554805fec85953f1d8ca72c0fc12b6977af7ddb512276f1"
    );

    let mut changed = level.clone();
    changed.time = 20000;
    changed.rain_time = 1234;
    changed.raining = true;
    changed.thunder_time = 5678;
    changed.thundering = true;
    let Tag::Compound(data) = changed.data_tag(None) else {
        panic!("Data compound")
    };
    assert_eq!(
        level_known_sha256(&data).unwrap(),
        "2aa9bb8c867202df38b03ba30f0b7590c7afc1660c061cad75bfb807ab9fad0f"
    );
    let Tag::Compound(data) = level.data_tag(None) else {
        panic!("Data compound")
    };
    assert_eq!(
        names(&data),
        [
            "RandomSeed",
            "SpawnX",
            "SpawnY",
            "SpawnZ",
            "Time",
            "SizeOnDisk",
            "LastPlayed",
            "LevelName",
            "version",
            "rainTime",
            "raining",
            "thunderTime",
            "thundering",
        ]
    );
}

#[test]
fn level_writer_round_trips_and_drops_unknown_source_fields() {
    let mut level = source_level();
    level.last_played = 1234;
    let player = native_player_tag(&corpus_player_state()).unwrap();
    let gzip = native_level_gzip(&level, Some(&player)).unwrap();
    let root = read_level_root(&gzip).unwrap();
    let data = level_data_fields(&root).unwrap();
    assert_eq!(data.len(), 14);
    let written_player = &data.iter().find(|(name, _)| name == "Player").unwrap().1;
    assert_eq!(
        tag_canon(written_player).unwrap(),
        tag_canon(&player).unwrap()
    );
    assert_eq!(NativeLevelState::from_data_fields(data).unwrap(), level);

    // Extra source fields are not part of the native `ei` field set and are
    // therefore never written back.
    let mut fields = data.to_vec();
    fields.push(("Future".to_owned(), Tag::Int(7)));
    let parsed = NativeLevelState::from_data_fields(&fields).unwrap();
    assert_eq!(parsed, level);
    let Tag::Compound(written) = parsed.data_tag(None) else {
        panic!("Data compound")
    };
    assert!(written.iter().all(|(name, _)| name != "Future"));
}

fn pattern_chunk_state<'a>(
    chunk: &'a ChunkData,
    height: &'a [u8; 256],
    entities: &'a [Tag],
    tiles: &'a [Tag],
) -> NativeChunkState<'a> {
    NativeChunkState {
        x: -2,
        z: 7,
        last_update: 99,
        terrain_populated: true,
        data: chunk,
        height_map: height,
        entities,
        tile_entities: tiles,
    }
}

fn entity_tag() -> Tag {
    Tag::Compound(vec![
        ("id".to_owned(), Tag::String("Sheep".to_owned())),
        ("Health".to_owned(), Tag::Short(8)),
        (
            "Pos".to_owned(),
            Tag::List {
                element_type: TagType::Double,
                values: vec![Tag::Double(1.5), Tag::Double(64.0), Tag::Double(-2.5)],
            },
        ),
    ])
}

fn tile_tag() -> Tag {
    Tag::Compound(vec![
        ("id".to_owned(), Tag::String("Chest".to_owned())),
        ("x".to_owned(), Tag::Int(1)),
        ("y".to_owned(), Tag::Int(2)),
        ("z".to_owned(), Tag::Int(3)),
        (
            "Items".to_owned(),
            Tag::List {
                element_type: TagType::Byte,
                values: vec![],
            },
        ),
    ])
}

#[test]
fn chunk_writer_is_fresh_and_preserves_opaque_entity_and_tile_tags() {
    let chunk = chunk_with_pattern();
    let height: [u8; 256] = std::array::from_fn(|index| (index % 120) as u8);
    let entity = entity_tag();
    let tile = tile_tag();
    let state = pattern_chunk_state(
        &chunk,
        &height,
        std::slice::from_ref(&entity),
        std::slice::from_ref(&tile),
    );
    let bytes = native_chunk_nbt(&state).unwrap();
    let root = parsed(&bytes);
    let fields = level_fields(&root);
    assert_eq!(names(fields), NATIVE_LEVEL_ORDER);
    let Tag::List {
        element_type,
        values,
    } = field(fields, "Entities")
    else {
        panic!("Entities list")
    };
    assert_eq!(*element_type, TagType::Compound);
    assert_eq!(values.len(), 1);
    assert_eq!(tag_canon(&values[0]).unwrap(), tag_canon(&entity).unwrap());
    let Tag::List {
        element_type,
        values,
    } = field(fields, "TileEntities")
    else {
        panic!("TileEntities list")
    };
    assert_eq!(*element_type, TagType::Compound);
    assert_eq!(values.len(), 1);
    assert_eq!(tag_canon(&values[0]).unwrap(), tag_canon(&tile).unwrap());
    assert_eq!(field(fields, "LastUpdate"), &Tag::Long(99));
    assert_eq!(field(fields, "TerrainPopulated"), &Tag::Byte(1));
    assert_eq!(
        field(fields, "HeightMap"),
        &Tag::ByteArray(height.iter().map(|value| *value as i8).collect())
    );

    // The fresh native tree keeps only the eleven `to.a` fields, while the
    // preserved-tree helper keeps unknown root/Level tags.
    let source_root = NamedTag {
        name: String::new(),
        value: Tag::Compound(vec![
            (
                "Level".to_owned(),
                Tag::Compound(vec![
                    ("xPos".to_owned(), Tag::Int(5)),
                    ("Future".to_owned(), Tag::String("kept".to_owned())),
                ]),
            ),
            ("FutureRoot".to_owned(), Tag::Int(1)),
        ]),
    };
    let fresh = native_chunk_root(&state).unwrap();
    let fresh_fields = level_fields(&fresh);
    assert!(fresh_fields.iter().all(|(name, _)| name != "Future"));
    let Tag::Compound(fresh_root) = &fresh.value else {
        panic!("root")
    };
    assert!(fresh_root.iter().all(|(name, _)| name != "FutureRoot"));

    let preserved = with_native_chunk_fields(&source_root, &state).unwrap();
    let Tag::Compound(preserved_root) = &preserved.value else {
        panic!("root")
    };
    assert_eq!(field(preserved_root, "FutureRoot"), &Tag::Int(1));
    let preserved_fields = level_fields(&preserved);
    assert_eq!(
        field(preserved_fields, "Future"),
        &Tag::String("kept".to_owned())
    );
    assert_eq!(field(preserved_fields, "xPos"), &Tag::Int(-2));
}

#[test]
fn native_list_uses_byte_element_type_when_empty() {
    assert_eq!(
        native_list("Entities", &[]).unwrap(),
        Tag::List {
            element_type: TagType::Byte,
            values: vec![],
        }
    );
    assert_eq!(
        native_list("Entities", std::slice::from_ref(&entity_tag())).unwrap(),
        Tag::List {
            element_type: TagType::Compound,
            values: vec![entity_tag()],
        }
    );
    let mixed = [entity_tag(), Tag::Int(1)];
    assert!(native_list("Entities", &mixed).is_err());
}

#[test]
fn height_scan_matches_incremental_replay() {
    let opacity = opacity_table();
    let mut blocks = blocks_with(&[(2, 10, 11, 1), (2, 64, 11, 3)]);
    let (mut map, minimum) = scan_chunk_height_map(&blocks, &opacity).unwrap();
    assert_eq!(map[(11 << 4) | 2], 65);
    assert_eq!(minimum, 0); // the other columns are empty

    // Raise an opaque block above the old top.
    blocks[(2 << 11) | (11 << 7) | 70] = 1;
    apply_height_after_block_edit(&mut map, &blocks, 2, 70, 11, 1, &opacity).unwrap();
    assert_eq!(map, scan_chunk_height_map(&blocks, &opacity).unwrap().0);

    // Removing the current top rescans; the dirt at y=64 becomes the top.
    blocks[(2 << 11) | (11 << 7) | 70] = 0;
    apply_height_after_block_edit(&mut map, &blocks, 2, 70, 11, 0, &opacity).unwrap();
    assert_eq!(map[(11 << 4) | 2], 65);
    assert_eq!(map, scan_chunk_height_map(&blocks, &opacity).unwrap().0);
    // Removing the new top falls back to the stone at y=10.
    blocks[(2 << 11) | (11 << 7) | 64] = 0;
    apply_height_after_block_edit(&mut map, &blocks, 2, 64, 11, 0, &opacity).unwrap();
    assert_eq!(map[(11 << 4) | 2], 11);
    assert_eq!(map, scan_chunk_height_map(&blocks, &opacity).unwrap().0);

    // The native scan starts at index y-1, so a block at y=127 is never
    // seen by `lm.b()`/`lm.c()`; a block at y=126 yields 127.
    let blocks = blocks_with(&[(0, 127, 0, 1)]);
    let (map, _) = scan_chunk_height_map(&blocks, &opacity).unwrap();
    assert_eq!(map[0], 0);
    let blocks = blocks_with(&[(0, 126, 0, 1)]);
    let (map, _) = scan_chunk_height_map(&blocks, &opacity).unwrap();
    assert_eq!(map[0], 127);
    assert_eq!(map[1], 0);
    // The incremental rule can still produce the unsigned 128 after a
    // placement at y=127 above a lower top (SAVE-001 contract).
    let mut blocks = blocks_with(&[(0, 5, 0, 1)]);
    let (mut map, _) = scan_chunk_height_map(&blocks, &opacity).unwrap();
    blocks[127] = 1;
    apply_height_after_block_edit(&mut map, &blocks, 0, 127, 0, 1, &opacity).unwrap();
    assert_eq!(map[0], 128);
}

#[test]
fn quit_plan_saves_two_chunks_per_call_in_native_slot_order() {
    let mut slots: Vec<Option<NativeChunkSaveState>> = (0..1024).map(|_| None).collect();
    for slot in [3, 7, 100, 101, 500] {
        slots[slot] = Some(NativeChunkSaveState {
            dirty: true,
            entity_dirty: false,
            last_save: 10,
            save_disabled: false,
        });
    }
    let plan = native_quit_plan(&slots, 10);
    assert_eq!(
        plan,
        vec![
            NativeQuitCall {
                write_level: true,
                saved: vec![3, 7],
            },
            NativeQuitCall {
                write_level: false,
                saved: vec![100, 101],
            },
            NativeQuitCall {
                write_level: false,
                saved: vec![500],
            },
        ]
    );

    let empty: Vec<Option<NativeChunkSaveState>> = (0..1024).map(|_| None).collect();
    assert_eq!(
        native_quit_plan(&empty, 10),
        vec![NativeQuitCall {
            write_level: true,
            saved: vec![],
        }]
    );

    let entity = NativeChunkSaveState {
        dirty: false,
        entity_dirty: true,
        last_save: 10,
        save_disabled: false,
    };
    assert!(!native_chunk_needs_save(entity, 609, false));
    assert!(native_chunk_needs_save(entity, 610, false));
    assert!(native_chunk_needs_save(entity, 11, true));
    assert!(!native_chunk_needs_save(entity, 10, true));
    let disabled = NativeChunkSaveState {
        dirty: true,
        save_disabled: true,
        ..entity
    };
    assert!(!native_chunk_needs_save(disabled, 10_000, false));
}

#[test]
fn new_region_creation_charges_the_header_once() {
    let limits = RegionLimits::default();
    let mut transaction = NativeRegionTransaction::new();
    let first = transaction
        .save_chunk(0, 0, b"chunk-payload", 11, limits)
        .unwrap();
    assert_eq!(first.allocation, NativeAllocation::Grow);
    assert_eq!(first.allocation_delta_bytes, 8192 + 4096);
    let state = transaction.get(0, 0).unwrap();
    assert_eq!(state.bytes().len(), 8192 + 4096);
    assert_eq!(state.pending_header_delta(), 0);
    assert_eq!(
        RegionFile::open(state.bytes(), limits)
            .unwrap()
            .read_local(0, 0)
            .unwrap()
            .unwrap()
            .nbt,
        b"chunk-payload"
    );

    // Same sector count: rewrite in place, no further growth.
    let second = transaction
        .save_chunk(0, 0, b"second-payload", 12, limits)
        .unwrap();
    assert_eq!(second.allocation, NativeAllocation::Rewrite);
    assert_eq!(second.allocation_delta_bytes, 0);

    // A different region file starts with its own header delta.
    let other = transaction
        .save_chunk(-1, 0, b"other-region", 13, limits)
        .unwrap();
    assert_eq!(other.allocation_delta_bytes, 8192 + 4096);

    let missing = NativeRegionState::create_missing();
    assert_eq!(missing.pending_header_delta(), 8192);
    assert_eq!(missing.bytes().len(), 8192);
}

#[test]
fn second_save_accumulates_the_first_allocation_delta() {
    let source = 3_407_872_i64;
    let delta = 8192_u64 + 4096;
    let accumulated = size_on_disk_with_allocation(source, delta).unwrap();
    assert_eq!(accumulated, source + 12288);
    assert_eq!(
        size_on_disk_status("first", source, source, 12288),
        "first_save_unchanged"
    );
    assert_eq!(
        size_on_disk_status("second", accumulated, source, 12288),
        "second_save_accumulated"
    );
    assert_eq!(
        size_on_disk_status("second", accumulated + 1, source, 12288),
        "violated"
    );
    assert_eq!(
        size_on_disk_status("first", source + 1, source, 12288),
        "violated"
    );
}

#[test]
fn chunk_and_region_projections_match_the_python_protocol() {
    let chunk = chunk_with_pattern();
    let height = [0_u8; 256];
    let exact_state = pattern_chunk_state(&chunk, &height, &[], &[]);
    let exact_bytes = native_chunk_nbt(&exact_state).unwrap();
    let level_bytes = beta_core::save::level_tag_bytes(&exact_bytes).unwrap();
    assert_eq!(
        chunk_projection(&exact_bytes).unwrap(),
        format!("exact:{}", sha256_hex(level_bytes))
    );

    let entity = entity_tag();
    let tile = tile_tag();
    let entity_state = pattern_chunk_state(
        &chunk,
        &height,
        std::slice::from_ref(&entity),
        std::slice::from_ref(&tile),
    );
    let entity_bytes = native_chunk_nbt(&entity_state).unwrap();
    let projection = chunk_projection(&entity_bytes).unwrap();
    let entity_root = parsed(&entity_bytes);
    let fields = level_fields(&entity_root);
    let mut normalized = fields.to_vec();
    for (name, element) in [
        ("Entities", TagType::Compound),
        ("TileEntities", TagType::Compound),
    ] {
        normalized
            .iter_mut()
            .find(|(key, _)| key == name)
            .unwrap()
            .1 = Tag::List {
            element_type: element,
            values: vec![],
        };
    }
    let expected = format!(
        "normalized:{}:e={}:t={}",
        sha256_hex(tag_canon(&Tag::Compound(normalized)).unwrap().as_bytes()),
        sha256_hex(tag_canon(&entity).unwrap().as_bytes()),
        sha256_hex(tag_canon(&tile).unwrap().as_bytes()),
    );
    assert_eq!(projection, expected);

    let chunks = chunks_projection([(0, 0, Some(exact_bytes.as_slice())), (-1, -2, None)]).unwrap();
    let expected_entries = vec![
        "-1,-2:absent".to_owned(),
        format!("0,0:exact:{}", sha256_hex(level_bytes)),
    ];
    assert_eq!(chunks.entries, expected_entries);
    assert_eq!(chunks.absent, 1);
    assert_eq!(chunks.present, 1);
    assert_eq!(
        chunks.sha256,
        sha256_hex(expected_entries.join("\n").as_bytes())
    );

    let limits = RegionLimits::default();
    let mut transaction = NativeRegionTransaction::new();
    transaction.save_chunk(0, 0, b"payload", 7, limits).unwrap();
    let region_bytes = transaction.get(0, 0).unwrap().bytes();
    let regions = regions_projection([(0, 0, Some(region_bytes))], limits).unwrap();
    let expected_line = format!("0,0:0:{}", sha256_hex(b"payload"));
    assert_eq!(regions.lines, vec![expected_line.clone()]);
    assert_eq!(regions.sha256, sha256_hex(expected_line.as_bytes()));
    let absent = regions_projection([(0, 0, None)], limits).unwrap();
    assert_eq!(absent.lines, vec!["0,0:absent".to_owned()]);
}

#[test]
fn canonical_status_helpers_match_the_protocol() {
    assert_eq!(last_played_status(1000, 1000, 1000, 2000), "unchanged");
    assert_eq!(last_played_status(1500, 1000, 1000, 2000), "updated");
    assert_eq!(last_played_status(3500, 1000, 1000, 2000), "violated");

    let source = "aa";
    let first = "bb";
    assert_eq!(
        level_dat_old_status(Some("aa"), "first", source, first),
        "source"
    );
    assert_eq!(
        level_dat_old_status(Some("bb"), "second", source, first),
        "first-save"
    );
    assert_eq!(level_dat_old_status(None, "first", source, first), "absent");
    assert_eq!(
        level_dat_old_status(Some("cc"), "first", source, first),
        "violated"
    );

    let before = vec!["r.0.0.mcr".to_owned()];
    assert_eq!(new_region_status(None, false, &before, &before), "absent");
    assert_eq!(
        new_region_status(Some((0, 0)), true, &before, &before),
        "created"
    );
    assert_eq!(
        new_region_status(Some((0, 0)), false, &before, &before),
        "violated"
    );
}

#[test]
fn block_edit_helper_keeps_metadata_edits_height_neutral() {
    let opacity = opacity_table();
    let mut blocks = blocks_with(&[(10, 68, 2, 17), (10, 40, 2, 1)]);
    let (mut map, _) = scan_chunk_height_map(&blocks, &opacity).unwrap();
    let column = (2 << 4) | 10;
    let before = map[column];
    // Metadata-only edit: the block id stays 17 (opaque) below the top.
    apply_height_after_block_edit(&mut map, &blocks, 10, 68, 2, 17, &opacity).unwrap();
    assert_eq!(map[column], before);
    // The full scan agrees with the replay after a real id change.
    blocks[(10 << 11) | (2 << 7) | 68] = 1;
    apply_height_after_block_edit(&mut map, &blocks, 10, 68, 2, 1, &opacity).unwrap();
    assert_eq!(map, scan_chunk_height_map(&blocks, &opacity).unwrap().0);
    let _ = BlockData::default();
}
