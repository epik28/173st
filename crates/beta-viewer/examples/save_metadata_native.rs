#[path = "../src/save_metadata.rs"]
mod save_metadata;
use beta_core::{
    chunk::{BlockData, ChunkData},
    nbt::{self, NamedTag, Tag, TagType},
    region::{RegionFile, RegionLimits},
    region_edit,
};
fn main() {
    let mut old = ChunkData::new();
    for (y, id) in [(10, 17), (11, 35)] {
        old.set(
            3,
            y,
            4,
            BlockData {
                id,
                ..Default::default()
            },
        )
        .unwrap();
    }
    let mut new = old.clone();
    new.set(
        3,
        10,
        4,
        BlockData {
            id: 17,
            metadata: 2,
            ..Default::default()
        },
    )
    .unwrap();
    new.set(
        3,
        11,
        4,
        BlockData {
            id: 35,
            metadata: 14,
            ..Default::default()
        },
    )
    .unwrap();
    let (blocks, data, block, sky) = old.raw_arrays();
    let array = |v: &[u8]| Tag::ByteArray(v.iter().map(|x| *x as i8).collect());
    let mut height = [0; 256];
    height[(4 << 4) | 3] = 12;
    let root = NamedTag {
        name: String::new(),
        value: Tag::Compound(vec![(
            "Level".into(),
            Tag::Compound(vec![
                ("xPos".into(), Tag::Int(0)),
                ("zPos".into(), Tag::Int(0)),
                ("Blocks".into(), array(blocks)),
                ("Data".into(), array(data)),
                ("BlockLight".into(), array(block)),
                ("SkyLight".into(), array(sky)),
                ("HeightMap".into(), array(&height)),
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
                ("Custom".into(), Tag::Long(42)),
            ]),
        )]),
    };
    let nbt = nbt::write_named(&root, nbt::Limits::default()).unwrap();
    let original =
        region_edit::replace_local(&vec![0; 8192], 0, 0, &nbt, 1, RegionLimits::default()).unwrap();
    let original = region_edit::replace_local(
        &original,
        1,
        0,
        b"unmodified-neighbor",
        7,
        RegionLimits::default(),
    )
    .unwrap();
    let out = save_metadata::compose(&original, (0, 0), &nbt, &old, &new, 42).unwrap();
    let dir = std::path::Path::new(std::env::args().nth(1).as_ref().unwrap()).to_path_buf();
    std::fs::write(dir.join("r.0.0.mcr"), out).unwrap();
    std::fs::write(dir.join(".region-input-copy"), "REGION-001 copied inputs\n").unwrap();
    assert!(save_metadata::compose(&original, (0, 0), &nbt, &old, &old, 42).is_err());
    let mut wrong = new.clone();
    wrong
        .set(
            3,
            10,
            4,
            BlockData {
                id: 17,
                metadata: 2,
                sky_light: 1,
                ..Default::default()
            },
        )
        .unwrap();
    assert!(save_metadata::compose(&original, (0, 0), &nbt, &old, &wrong, 42).is_err());
    assert!(RegionFile::open(&original, RegionLimits::default()).is_ok());
}
