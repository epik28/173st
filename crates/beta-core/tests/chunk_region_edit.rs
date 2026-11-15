//! In-memory integration only: this does not save a playable world.
use beta_core::{
    chunk::{BlockData, ChunkData},
    chunk_edit::with_chunk_data,
    nbt::{self, NamedTag, Tag},
    region::{RegionFile, RegionLimits},
    region_edit::replace_local,
    world::load_chunk_nbt,
};

#[test]
fn edited_chunk_round_trips_through_region_without_changing_its_neighbor() {
    let root = NamedTag {
        name: String::new(),
        value: Tag::Compound(vec![(
            "Level".into(),
            Tag::Compound(vec![
                ("xPos".into(), Tag::Int(0)),
                ("zPos".into(), Tag::Int(0)),
                ("Blocks".into(), Tag::ByteArray(vec![0; 32768])),
                ("Data".into(), Tag::ByteArray(vec![0; 16384])),
                ("BlockLight".into(), Tag::ByteArray(vec![0; 16384])),
                ("SkyLight".into(), Tag::ByteArray(vec![0; 16384])),
                ("HeightMap".into(), Tag::ByteArray(vec![0; 256])),
                ("Unmodeled".into(), Tag::String("preserved".into())),
            ]),
        )]),
    };
    let nbt_limits = nbt::Limits::default();
    let region_limits = RegionLimits::default();
    let mut chunk = ChunkData::new();
    chunk
        .set(
            4,
            70,
            3,
            BlockData {
                id: 17,
                metadata: 2,
                block_light: 4,
                sky_light: 9,
            },
        )
        .unwrap();
    let edited_root = with_chunk_data(&root, &chunk).unwrap();
    let encoded = nbt::write_named(&edited_root, nbt_limits).unwrap();
    let empty = vec![0_u8; 8192];
    let neighbor = replace_local(&empty, 1, 0, b"untouched neighbor", 7, region_limits).unwrap();
    let before = neighbor.clone();
    let updated = replace_local(&neighbor, 0, 0, &encoded, 9, region_limits).unwrap();
    assert_eq!(neighbor, before);
    let region = RegionFile::open(&updated, region_limits).unwrap();
    assert_eq!(
        region.read_local(1, 0).unwrap().unwrap().nbt,
        b"untouched neighbor"
    );
    let payload = region.read_local(0, 0).unwrap().unwrap().nbt;
    let loaded = load_chunk_nbt(payload, (0, 0), nbt_limits).unwrap();
    assert_eq!(loaded.data, chunk);
    // Named compounds are serialized in canonical order, so compare their
    // deterministic wire encoding rather than original insertion order.
    assert_eq!(nbt::write_named(&loaded.root, nbt_limits).unwrap(), encoded);
}
