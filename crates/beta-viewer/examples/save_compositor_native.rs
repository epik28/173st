//! Emit a synthetic composed region or its chunk NBT for the native qj check.
use beta_core::{
    chunk::{BlockData, ChunkData},
    nbt::{self, NamedTag, Tag, TagType},
    region::RegionLimits,
    region_edit,
};
use beta_viewer::save_compositor::{
    BlockIdEdit, SingleChunkSaveRequest, compose_single_chunk_save,
};
use std::io::{self, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut old = ChunkData::new();
    old.set(
        3,
        10,
        4,
        BlockData {
            id: 1,
            ..Default::default()
        },
    )?;
    let mut new = old.clone();
    new.set(
        3,
        10,
        4,
        BlockData {
            id: 3,
            ..Default::default()
        },
    )?;
    let mut height = [0u8; 256];
    height[(4 << 4) | 3] = 11;
    let (blocks, data, block_light, sky_light) = old.raw_arrays();
    let array = |bytes: &[u8]| Tag::ByteArray(bytes.iter().map(|b| *b as i8).collect());
    let entity = Tag::Compound(vec![
        ("id".into(), Tag::String("Item".into())),
        ("Health".into(), Tag::Short(5)),
        ("Age".into(), Tag::Short(17)),
        (
            "Item".into(),
            Tag::Compound(vec![
                ("id".into(), Tag::Short(6)),
                ("Count".into(), Tag::Byte(3)),
                ("Damage".into(), Tag::Short(2)),
            ]),
        ),
        ("CustomUnknown".into(), Tag::Long(123456789)),
    ]);
    let root = NamedTag {
        name: "".into(),
        value: Tag::Compound(vec![(
            "Level".into(),
            Tag::Compound(vec![
                ("xPos".into(), Tag::Int(0)),
                ("zPos".into(), Tag::Int(0)),
                ("Blocks".into(), array(blocks)),
                ("Data".into(), array(data)),
                ("BlockLight".into(), array(block_light)),
                ("SkyLight".into(), array(sky_light)),
                ("HeightMap".into(), array(&height)),
                (
                    "Entities".into(),
                    Tag::List {
                        element_type: TagType::Compound,
                        values: vec![entity.clone()],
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
    let source_nbt = nbt::write_named(&root, nbt::Limits::default())?;
    let source_region = region_edit::replace_local(
        &vec![0; 8192],
        0,
        0,
        &source_nbt,
        5,
        RegionLimits::default(),
    )?;
    let result = compose_single_chunk_save(SingleChunkSaveRequest {
        source_region: &source_region,
        chunk_coords: (0, 0),
        source_chunk_nbt: &source_nbt,
        old_chunk: &old,
        new_chunk: &new,
        old_height_map: &height,
        edits: &[BlockIdEdit {
            x: 3,
            y: 10,
            z: 4,
            old_id: 1,
            new_id: 3,
        }],
        timestamp: 42,
    })?;
    let (roundtrip, used) = nbt::read_named(&result.chunk_nbt, nbt::Limits::default())?;
    assert_eq!(used, result.chunk_nbt.len());
    let Tag::Compound(root_fields) = roundtrip.value else {
        return Err("root not compound".into());
    };
    let Tag::Compound(level) = &root_fields[0].1 else {
        return Err("Level not compound".into());
    };
    let (source_root, _) = nbt::read_named(&source_nbt, nbt::Limits::default())?;
    let Tag::Compound(source_root_fields) = source_root.value else {
        return Err("source root not compound".into());
    };
    let Tag::Compound(source_level) = &source_root_fields[0].1 else {
        return Err("source Level not compound".into());
    };
    let source_entities = source_level
        .iter()
        .find(|(name, _)| name == "Entities")
        .ok_or("source Entities missing")?;
    assert_eq!(
        level.iter().find(|(name, _)| name == "Entities"),
        Some(source_entities)
    );
    let output = match std::env::args().nth(1).as_deref() {
        Some("region") => &result.region_bytes,
        Some("nbt") => &result.chunk_nbt,
        _ => return Err("expected region or nbt argument".into()),
    };
    io::stdout().write_all(output)?;
    Ok(())
}
