//! Construct synthetic save candidates under a caller-supplied temporary directory.
use beta_core::{
    chunk::{BlockData, ChunkData},
    items::{Inventory, ItemStack},
    nbt::{self, NamedTag, Tag, TagType},
    region::RegionLimits,
    region_edit,
};
use beta_viewer::{
    player_inventory_save::PlayerSaveState,
    save_compositor::BlockIdEdit,
    save_transaction::{self, ChunkChange, RegionChanges},
};
use std::{error::Error, path::PathBuf};

struct Source {
    nbt: Vec<u8>,
    old: ChunkData,
    new: ChunkData,
    height: [u8; 256],
    edits: Vec<BlockIdEdit>,
}
fn source(coords: (i32, i32)) -> Result<Source, Box<dyn Error>> {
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
    let mut height = [0; 256];
    height[(4 << 4) | 3] = 11;
    let (blocks, meta, block_light, sky_light) = old.raw_arrays();
    let array = |v: &[u8]| Tag::ByteArray(v.iter().map(|b| *b as i8).collect());
    let root = NamedTag {
        name: String::new(),
        value: Tag::Compound(vec![(
            "Level".into(),
            Tag::Compound(vec![
                ("xPos".into(), Tag::Int(coords.0)),
                ("zPos".into(), Tag::Int(coords.1)),
                ("Blocks".into(), array(blocks)),
                ("Data".into(), array(meta)),
                ("BlockLight".into(), array(block_light)),
                ("SkyLight".into(), array(sky_light)),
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
                ("Custom".into(), Tag::Long(123456)),
            ]),
        )]),
    };
    Ok(Source {
        nbt: nbt::write_named(&root, nbt::Limits::default())?,
        old,
        new,
        height,
        edits: vec![BlockIdEdit {
            x: 3,
            y: 10,
            z: 4,
            old_id: 1,
            new_id: 3,
        }],
    })
}
fn change(coords: (i32, i32), s: &Source, timestamp: u32) -> ChunkChange<'_> {
    ChunkChange {
        coords,
        source_nbt: &s.nbt,
        old: &s.old,
        new: &s.new,
        height: &s.height,
        edits: &s.edits,
        timestamp,
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    let dir = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("expected output directory")?,
    );
    // Caller creates an empty isolated temporary directory. Never touch existing files.
    let input = dir.join("input");
    std::fs::create_dir(&input)?;
    std::fs::write(
        input.join(".region-input-copy"),
        "REGION-001 copied inputs\n",
    )?;
    let a = source((-1, 1))?;
    let b = source((-2, 1))?;
    let c = source((32, -1))?;
    let neighbor_a = source((-3, 1))?;
    let neighbor_b = source((33, -1))?;
    let limits = RegionLimits::default();
    let mut reg_a = vec![0; 8192];
    for (x, chunk) in [(31, &a), (30, &b), (29, &neighbor_a)] {
        reg_a = region_edit::replace_local(&reg_a, x, 1, &chunk.nbt, 7, limits)?;
    }
    let mut reg_b = vec![0; 8192];
    for (x, chunk) in [(0, &c), (1, &neighbor_b)] {
        reg_b = region_edit::replace_local(&reg_b, x, 31, &chunk.nbt, 8, limits)?;
    }
    let changes_a = [change((-1, 1), &a, 101), change((-2, 1), &b, 102)];
    let changes_b = [change((32, -1), &c, 103)];
    let mut inventory = Inventory::new();
    inventory.set_slot(0, Some(ItemStack::new(1, 5, 0)?))?;
    inventory.set_slot(35, Some(ItemStack::new(17, 2, 3)?))?;
    let player = PlayerSaveState {
        position: [-0.1, 65.0, 16.1],
        health: 17,
        air: 321,
        fire: -80,
        inventory,
    };
    let level = NamedTag {
        name: String::new(),
        value: Tag::Compound(vec![(
            "Data".into(),
            Tag::Compound(vec![
                ("Player".into(), Tag::Compound(vec![])),
                ("CustomLevel".into(), Tag::Int(9876)),
            ]),
        )]),
    };
    let out = save_transaction::prepare(
        &level,
        &player,
        &[
            RegionChanges {
                region_coords: (-1, 0),
                source: &reg_a,
                chunks: &changes_a,
            },
            RegionChanges {
                region_coords: (1, -1),
                source: &reg_b,
                chunks: &changes_b,
            },
        ],
    )?;
    std::fs::write(input.join("r.-1.0.mcr"), &out.regions[&(-1, 0)])?;
    std::fs::write(input.join("r.1.-1.mcr"), &out.regions[&(1, -1)])?;
    std::fs::write(dir.join("neighbor_a.nbt"), &neighbor_a.nbt)?;
    std::fs::write(dir.join("neighbor_b.nbt"), &neighbor_b.nbt)?;
    std::fs::write(
        dir.join("level.nbt"),
        nbt::write_named(&out.level, nbt::Limits::default())?,
    )?;
    Ok(())
}
