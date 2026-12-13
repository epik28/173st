//! Focused SAVE-001-A01 tests for the beta-core save primitives:
//! native chunk NBT round-trip, unknown-tag preservation, atomicity of the
//! bounded player/metadata writers, negative coordinates, sector boundaries
//! and canonical-hash cross-checks against the `sha2` crate.

use beta_core::chunk::{BlockData, ChunkData, split_block_coord};
use beta_core::nbt::{Limits, NamedTag, Tag, TagType, read_named};
use beta_core::region::{RegionFile, RegionLimits};
use beta_core::region_edit::{native_sector_count, native_timestamp, replace_native};
use beta_core::save::{
    LevelMetadataUpdate, NativeChunkState, SupportedInventoryEntry, SupportedPlayerFields,
    level_tag_bytes, native_chunk_nbt, native_chunk_root, player_supported_canon,
    player_supported_sha256, read_level_root, region_projection, sha256_hex, with_level_metadata,
    with_native_chunk_fields, with_supported_player_fields,
};
use beta_core::world::load_chunk_nbt;
use sha2::{Digest, Sha256};

fn sha2_hex(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn pattern_data(fill: u8) -> ChunkData {
    let mut data = ChunkData::from_raw(
        vec![fill; beta_core::chunk::BLOCKS_LEN],
        vec![0x21; beta_core::chunk::NIBBLES_LEN],
        vec![0x43; beta_core::chunk::NIBBLES_LEN],
        vec![0x65; beta_core::chunk::NIBBLES_LEN],
    )
    .unwrap();
    data.set(
        3,
        10,
        4,
        BlockData {
            id: 3,
            metadata: 0,
            block_light: 0,
            sky_light: 15,
        },
    )
    .unwrap();
    data
}

fn state<'a>(
    x: i32,
    z: i32,
    data: &'a ChunkData,
    height_map: &'a [u8; 256],
) -> NativeChunkState<'a> {
    NativeChunkState {
        x,
        z,
        last_update: 1437,
        terrain_populated: true,
        data,
        height_map,
        entities: &[],
        tile_entities: &[],
    }
}

fn level_root() -> NamedTag {
    fn compound(fields: Vec<(&str, Tag)>) -> Tag {
        Tag::Compound(
            fields
                .into_iter()
                .map(|(name, value)| (name.to_owned(), value))
                .collect(),
        )
    }
    let player = compound(vec![
        (
            "Pos",
            Tag::List {
                element_type: TagType::Double,
                values: vec![Tag::Double(0.0), Tag::Double(65.0), Tag::Double(0.0)],
            },
        ),
        ("Health", Tag::Short(20)),
        ("Air", Tag::Short(300)),
        ("Fire", Tag::Short(-20)),
        ("Score", Tag::Int(7)),
        (
            "Inventory",
            Tag::List {
                element_type: TagType::Compound,
                values: vec![compound(vec![
                    ("Slot", Tag::Byte(36)),
                    ("id", Tag::Short(298)),
                    ("Count", Tag::Byte(1)),
                    ("Damage", Tag::Short(0)),
                ])],
            },
        ),
    ]);
    NamedTag {
        name: String::new(),
        value: compound(vec![(
            "Data",
            compound(vec![
                ("Time", Tag::Long(1437)),
                ("LastPlayed", Tag::Long(111)),
                ("SizeOnDisk", Tag::Long(3407872)),
                ("version", Tag::Int(19132)),
                ("Player", player),
            ]),
        )]),
    }
}

fn supported_fields() -> SupportedPlayerFields {
    SupportedPlayerFields {
        pos: [
            f64::from_bits(0xc022_0000_0000_0000), // -9.0
            f64::from_bits(0x4050_a7ae_1480_0000), // 65.0 + (double) 1.62f
            f64::from_bits(0xc014_0000_0000_0000), // -5.0
        ],
        health: 17,
        air: 321,
        fire: -80,
        inventory: vec![
            SupportedInventoryEntry {
                slot: 35,
                id: 17,
                count: 2,
                damage: 3,
            },
            SupportedInventoryEntry {
                slot: 0,
                id: 1,
                count: 5,
                damage: 0,
            },
        ],
    }
}

fn named_field<'a>(fields: &'a [(String, Tag)], name: &str) -> &'a Tag {
    &fields.iter().find(|(key, _)| key == name).unwrap().1
}

#[test]
fn native_chunk_round_trip_preserves_unknown_tags_and_negative_coords() {
    let data = pattern_data(1);
    let height_map = [64_u8; 256];
    let chunk_state = state(-1, -1, &data, &height_map);

    let bytes = native_chunk_nbt(&chunk_state).unwrap();
    let (_root, consumed) = read_named(&bytes, Limits::default()).unwrap();
    assert_eq!(consumed, bytes.len());
    let loaded = load_chunk_nbt(bytes.clone(), (-1, -1), Limits::default()).unwrap();
    assert_eq!((loaded.x, loaded.z, loaded.last_update), (-1, -1, 1437));
    assert!(loaded.terrain_populated);
    assert_eq!(loaded.data.raw_arrays(), data.raw_arrays());
    assert_eq!(loaded.height_map, height_map);
    assert!(loaded.entities.is_empty() && loaded.tile_entities.is_empty());

    // Unknown root/Level tags survive the preserved-tree writer, while the
    // eleven native fields are replaced.
    let mut preserved = native_chunk_root(&chunk_state).unwrap();
    let Tag::Compound(root_fields) = &mut preserved.value else {
        unreachable!()
    };
    root_fields.push(("FutureRoot".into(), Tag::String("kept".into())));
    let Tag::Compound(level_fields) = &mut root_fields[0].1 else {
        unreachable!()
    };
    level_fields.push((
        "FutureLevel".into(),
        Tag::List {
            element_type: TagType::Long,
            values: vec![Tag::Long(-5)],
        },
    ));
    let before = preserved.clone();
    let other = pattern_data(9);
    let updated =
        with_native_chunk_fields(&preserved, &state(-1, -1, &other, &height_map)).unwrap();
    assert_eq!(preserved, before);
    let Tag::Compound(updated_root) = &updated.value else {
        unreachable!()
    };
    assert_eq!(
        named_field(updated_root, "FutureRoot"),
        &Tag::String("kept".into())
    );
    let Tag::Compound(updated_level) = named_field(updated_root, "Level") else {
        unreachable!()
    };
    assert_eq!(
        named_field(updated_level, "FutureLevel"),
        &Tag::List {
            element_type: TagType::Long,
            values: vec![Tag::Long(-5)],
        }
    );
    assert_eq!(named_field(updated_level, "xPos"), &Tag::Int(-1));
    let Tag::ByteArray(blocks) = named_field(updated_level, "Blocks") else {
        unreachable!()
    };
    assert_eq!(blocks[3 * 2048 + 4 * 128 + 10], 3);

    // Duplicate native fields are rejected atomically.
    let mut duplicate = before;
    let Tag::Compound(root_fields) = &mut duplicate.value else {
        unreachable!()
    };
    let Tag::Compound(level_fields) = &mut root_fields[0].1 else {
        unreachable!()
    };
    level_fields.push(("Blocks".into(), Tag::ByteArray(vec![0; 32768])));
    let snapshot = duplicate.clone();
    assert!(with_native_chunk_fields(&duplicate, &chunk_state).is_err());
    assert_eq!(duplicate, snapshot);
}

#[test]
fn level_gzip_round_trip_and_metadata_writer_is_atomic() {
    let root = level_root();
    let gz = beta_core::save::gzip_nbt(&root).unwrap();
    let decoded = read_level_root(&gz).unwrap();
    let updated = with_level_metadata(
        &decoded,
        &LevelMetadataUpdate {
            last_played: Some(1800000000000),
            size_on_disk: Some(3407872),
            version: Some(19132),
        },
    )
    .unwrap();
    let fields = beta_core::save::level_data_fields(&updated).unwrap();
    assert_eq!(named_field(fields, "LastPlayed"), &Tag::Long(1800000000000));
    assert_eq!(named_field(fields, "Time"), &Tag::Long(1437));

    let mut wrong = root.clone();
    let Tag::Compound(wrong_root) = &mut wrong.value else {
        unreachable!()
    };
    let Tag::Compound(wrong_data) = &mut wrong_root[0].1 else {
        unreachable!()
    };
    wrong_data
        .iter_mut()
        .find(|(name, _)| name == "SizeOnDisk")
        .unwrap()
        .1 = Tag::Int(1);
    let snapshot = wrong.clone();
    assert!(
        with_level_metadata(
            &wrong,
            &LevelMetadataUpdate {
                last_played: None,
                size_on_disk: Some(1),
                version: None,
            },
        )
        .is_err()
    );
    assert_eq!(wrong, snapshot);
}

#[test]
fn supported_player_writer_preserves_armor_and_score_and_is_atomic() {
    let root = level_root();
    let before = root.clone();
    let updated = with_supported_player_fields(&root, &supported_fields()).unwrap();
    assert_eq!(root, before);

    let data = beta_core::save::level_data_fields(&updated).unwrap();
    let Tag::Compound(player) = named_field(data, "Player") else {
        unreachable!()
    };
    // Rust retains Score opaquely even though native gs.d drops it; the
    // canonical player projection does not include it either way.
    assert_eq!(named_field(player, "Score"), &Tag::Int(7));
    assert_eq!(named_field(player, "Health"), &Tag::Short(17));
    assert_eq!(named_field(player, "Air"), &Tag::Short(321));
    assert_eq!(named_field(player, "Fire"), &Tag::Short(-80));
    let Tag::List { values, .. } = named_field(player, "Inventory") else {
        unreachable!()
    };
    // Two replaced main slots (sorted) plus the preserved armor entry.
    assert_eq!(values.len(), 3);
    let slot_of = |tag: &Tag| {
        let Tag::Compound(fields) = tag else {
            unreachable!()
        };
        named_field(fields, "Slot").clone()
    };
    assert_eq!(slot_of(&values[0]), Tag::Byte(0));
    assert_eq!(slot_of(&values[1]), Tag::Byte(35));
    assert_eq!(slot_of(&values[2]), Tag::Byte(36));

    // Canonical text and hashes cross-checked against sha2.
    let canon = player_supported_canon(player).unwrap();
    assert_eq!(
        canon,
        "pos=c022000000000000,4050a7ae14800000,c014000000000000|health=17|air=321|fire=-80|inv=0,1,5,0;35,17,2,3"
    );
    assert_eq!(
        player_supported_sha256(player).unwrap(),
        sha2_hex(canon.as_bytes())
    );
    assert_eq!(sha256_hex(canon.as_bytes()), sha2_hex(canon.as_bytes()));

    let mut duplicate = supported_fields();
    duplicate.inventory.push(SupportedInventoryEntry {
        slot: 0,
        id: 1,
        count: 1,
        damage: 0,
    });
    assert!(with_supported_player_fields(&root, &duplicate).is_err());
    let mut non_finite = supported_fields();
    non_finite.pos[1] = f64::NAN;
    assert!(with_supported_player_fields(&root, &non_finite).is_err());
    assert_eq!(root, before);
}

#[test]
fn negative_coords_region_projection_and_sector_boundaries() {
    assert_eq!(split_block_coord(-9), (-1, 7));
    assert_eq!(split_block_coord(-5), (-1, 11));
    assert_eq!(split_block_coord(-1), (-1, 15));
    assert_eq!(split_block_coord(-16), (-1, 0));
    assert_eq!(split_block_coord(-17), (-2, 15));

    // Native qj sector-count boundaries: (len + 5) / 4096 + 1.
    assert_eq!(native_sector_count(4090), Some(1));
    assert_eq!(native_sector_count(4091), Some(2));
    assert_eq!(native_sector_count(8186), Some(2));
    assert_eq!(native_sector_count(8187), Some(3));
    assert_eq!(native_sector_count(255 * 4096 - 6), Some(255));
    assert_eq!(native_sector_count(255 * 4096 - 5), None);
    assert_eq!(native_timestamp(1794161159999), 1794161159);

    let limits = RegionLimits::default();
    let empty = vec![0_u8; 8192];
    let data_a = pattern_data(1);
    let data_b = pattern_data(3);
    let height_map = [64_u8; 256];
    let chunk_a = native_chunk_nbt(&state(-1, -1, &data_a, &height_map)).unwrap();
    let chunk_b = native_chunk_nbt(&state(0, 0, &data_b, &height_map)).unwrap();

    let first = replace_native(&empty, 31, 31, &chunk_a, 42, limits).unwrap();
    let second = replace_native(&first.bytes, 0, 0, &chunk_b, 43, limits).unwrap();
    assert_eq!(
        second.allocation_delta_bytes,
        u64::from(second.sector_count) * 4096
    );
    let projection = region_projection(&second.bytes, 1023, limits).unwrap();
    assert_eq!(projection.target_slot, 1023);
    assert_eq!(projection.occupied_slots, 2);
    assert_eq!(projection.target_nbt_sha256, sha2_hex(&chunk_a));
    assert_eq!(projection.target_decompressed_len, chunk_a.len());

    let region = RegionFile::open(&second.bytes, limits).unwrap();
    let record = region.read_local(31, 31).unwrap().unwrap();
    assert_eq!(record.nbt, chunk_a);
    assert_eq!(record.timestamp, 42);
    assert_eq!(
        projection.target_level_sha256,
        sha2_hex(level_tag_bytes(&chunk_a).unwrap())
    );

    let mut trailing = chunk_a.clone();
    trailing.push(0);
    assert!(level_tag_bytes(&trailing).is_err());
}
