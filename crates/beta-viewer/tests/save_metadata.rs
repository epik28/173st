//! Synthetic metadata save isolation and rejection tests.
#[path = "../src/save_metadata.rs"]
mod save_metadata;
use beta_core::{
    chunk::{BlockData, ChunkData},
    nbt::{self, NamedTag, Tag, TagType},
    region::{RegionFile, RegionLimits},
    region_edit, world,
};

struct Case {
    old: ChunkData,
    new: ChunkData,
    nbt: Vec<u8>,
    region: Vec<u8>,
}
fn entity_list(values: Vec<Tag>) -> Tag {
    Tag::List {
        element_type: TagType::Compound,
        values,
    }
}
fn setup() -> Case {
    let mut old = ChunkData::new();
    for (x, id) in [(3, 17), (4, 35), (5, 1)] {
        old.set(
            x,
            10,
            4,
            BlockData {
                id,
                ..Default::default()
            },
        )
        .unwrap();
    }
    let mut new = old.clone();
    for (x, id, metadata) in [(3, 17, 2), (4, 35, 14)] {
        new.set(
            x,
            10,
            4,
            BlockData {
                id,
                metadata,
                ..Default::default()
            },
        )
        .unwrap();
    }
    let (blocks, data, light, sky) = old.raw_arrays();
    let array = |v: &[u8]| Tag::ByteArray(v.iter().map(|v| *v as i8).collect());
    let root = NamedTag {
        name: String::new(),
        value: Tag::Compound(vec![(
            "Level".into(),
            Tag::Compound(vec![
                ("xPos".into(), Tag::Int(0)),
                ("zPos".into(), Tag::Int(0)),
                ("Blocks".into(), array(blocks)),
                ("Data".into(), array(data)),
                ("BlockLight".into(), array(light)),
                ("SkyLight".into(), array(sky)),
                ("HeightMap".into(), array(&[0; 256])),
                ("Entities".into(), entity_list(vec![])),
                ("TileEntities".into(), entity_list(vec![])),
                ("Unmodeled".into(), Tag::Int(123)),
            ]),
        )]),
    };
    let nbt = nbt::write_named(&root, nbt::Limits::default()).unwrap();
    let region =
        region_edit::replace_local(&vec![0; 8192], 0, 0, &nbt, 1, RegionLimits::default()).unwrap();
    Case {
        old,
        new,
        nbt,
        region,
    }
}
fn compose(case: &Case, new: &ChunkData) -> Result<Vec<u8>, save_metadata::MetadataSaveError> {
    save_metadata::compose(&case.region, (0, 0), &case.nbt, &case.old, new, 7)
}
#[test]
fn wool_and_log_metadata_round_trip_and_preserve_non_metadata() {
    let c = setup();
    let out = compose(&c, &c.new).unwrap();
    let region = RegionFile::open(&out, RegionLimits::default()).unwrap();
    let chunk = world::load_chunk_nbt(
        region.read_local(0, 0).unwrap().unwrap().nbt,
        (0, 0),
        nbt::Limits::default(),
    )
    .unwrap();
    assert_eq!(chunk.data.get(3, 10, 4).unwrap().metadata, 2);
    assert_eq!(chunk.data.get(4, 10, 4).unwrap().metadata, 14);
    assert_eq!(chunk.data.get(5, 10, 4).unwrap().id, 1);
    assert_eq!(chunk.data.raw_arrays().2, c.old.raw_arrays().2);
    assert_eq!(chunk.data.raw_arrays().3, c.old.raw_arrays().3);
    let Tag::Compound(root) = chunk.root.value else {
        panic!()
    };
    let Tag::Compound(level) = &root[0].1 else {
        panic!()
    };
    assert!(level.contains(&("Unmodeled".into(), Tag::Int(123))));
}
#[test]
fn reject_block_id_and_either_light_change() {
    let c = setup();
    for changed in [
        BlockData {
            id: 4,
            ..Default::default()
        },
        BlockData {
            id: 17,
            metadata: 2,
            sky_light: 1,
            ..Default::default()
        },
        BlockData {
            id: 17,
            metadata: 2,
            block_light: 1,
            ..Default::default()
        },
    ] {
        let mut new = c.new.clone();
        new.set(3, 10, 4, changed).unwrap();
        assert!(compose(&c, &new).is_err());
    }
}
#[test]
fn reject_unsupported_metadata_and_no_change() {
    let c = setup();
    let mut new = c.new.clone();
    new.set(
        5,
        10,
        4,
        BlockData {
            id: 1,
            metadata: 1,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(compose(&c, &new).is_err());
    new = c.new.clone();
    new.set(
        3,
        10,
        4,
        BlockData {
            id: 17,
            metadata: 4,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(compose(&c, &new).is_err());
    assert!(compose(&c, &c.old).is_err());
}
#[test]
fn reject_nonempty_entities_or_tile_entities() {
    for name in ["Entities", "TileEntities"] {
        let mut c = setup();
        let (mut root, _) = nbt::read_named(&c.nbt, nbt::Limits::default()).unwrap();
        let Tag::Compound(root_fields) = &mut root.value else {
            panic!()
        };
        let Tag::Compound(level) = &mut root_fields[0].1 else {
            panic!()
        };
        let entry = level.iter_mut().find(|(key, _)| key == name).unwrap();
        entry.1 = entity_list(vec![Tag::Compound(vec![])]);
        c.nbt = nbt::write_named(&root, nbt::Limits::default()).unwrap();
        c.region = region_edit::replace_local(&c.region, 0, 0, &c.nbt, 1, RegionLimits::default())
            .unwrap();
        assert!(compose(&c, &c.new).is_err(), "{name}");
    }
}
#[test]
fn reject_stale_and_wrong_source_region_without_mutation() {
    let c = setup();
    let before = c.region.clone();
    let other =
        region_edit::replace_local(&c.region, 0, 0, b"not matching", 8, RegionLimits::default())
            .unwrap();
    assert!(save_metadata::compose(&other, (0, 0), &c.nbt, &c.old, &c.new, 7).is_err());
    assert!(save_metadata::compose(&c.region, (1, 0), &c.nbt, &c.old, &c.new, 7).is_err());
    assert_eq!(c.region, before);
}
