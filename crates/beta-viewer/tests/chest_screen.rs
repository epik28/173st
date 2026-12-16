//! PRESENT-005-A02 chest-screen policy replay.
//!
//! `chest_screen` is a module of the `beta-viewer` binary, so this integration
//! test (which links the library crate only) cannot import it. It pins the A02
//! contract through the accepted A01 adapters instead: the C01 `hp`
//! layout/draw rows, the 63-slot container order, and the no-loss
//! close/commit policy. Screen vertices and the dormant block-54 guard are
//! unit-tested inside `crates/beta-viewer/src/chest_screen.rs`.
//!
//! Fixtures are only read; the chest lives entirely in memory.

use beta_core::{
    items::{Inventory, ItemStack},
    nbt::{Tag, TagType},
};
use beta_viewer::{
    chest_runtime::{ChestRuntime, empty_chest},
    chest_view::{self, ChestView, LOWER_UV, UPPER_UV},
};

const SLOTS_TSV: &str = include_str!("../../../tests/fixtures/container_ui/slots.tsv");
const LAYOUT_TSV: &str = include_str!("../../../tests/fixtures/container_ui/layout.tsv");

#[derive(Debug, Clone, Copy)]
struct DrawRow {
    u: u32,
    v: u32,
    w: u32,
    h: u32,
    dx: i32,
    dy: i32,
}

fn stack(id: u16, count: u8) -> ItemStack {
    ItemStack::new(id, count, 0).unwrap()
}

fn item_tag(slot: usize, id: i16, count: i8) -> Tag {
    Tag::Compound(vec![
        ("Slot".into(), Tag::Byte(slot as i8)),
        ("id".into(), Tag::Short(id)),
        ("Count".into(), Tag::Byte(count)),
        ("Damage".into(), Tag::Short(0)),
    ])
}

fn chest_tag(pos: [i32; 3], items: Vec<Tag>) -> Tag {
    Tag::Compound(vec![
        ("id".into(), Tag::String("Chest".into())),
        ("x".into(), Tag::Int(pos[0])),
        ("y".into(), Tag::Int(pos[1])),
        ("z".into(), Tag::Int(pos[2])),
        (
            "Items".into(),
            Tag::List {
                element_type: if items.is_empty() {
                    TagType::End
                } else {
                    TagType::Compound
                },
                values: items,
            },
        ),
    ])
}

fn hp_draw_rows() -> Vec<DrawRow> {
    let mut rows = Vec::new();
    for line in LAYOUT_TSV.lines().filter(|line| !line.starts_with('#')) {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields[0] == "draw" && fields[1] == "hp" {
            assert_eq!(fields[2], "gui/container.png");
            rows.push(DrawRow {
                u: fields[3].parse().unwrap(),
                v: fields[4].parse().unwrap(),
                w: fields[5].parse().unwrap(),
                h: fields[6].parse().unwrap(),
                dx: fields[7].parse().unwrap(),
                dy: fields[8].parse().unwrap(),
            });
        }
    }
    assert_eq!(rows.len(), 2);
    rows
}

fn chest_slot_rows() -> Vec<(usize, i32, i32)> {
    let mut chest = Vec::new();
    for line in SLOTS_TSV.lines().filter(|line| !line.starts_with('#')) {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields[0] != "chest" {
            continue;
        }
        chest.push((
            fields[1].parse().unwrap(),
            fields[2].parse().unwrap(),
            fields[3].parse().unwrap(),
        ));
    }
    assert_eq!(chest.len(), 63);
    chest
}

#[test]
fn hp_layout_and_draw_rows_replay_at_scales_1_2_3() {
    let draws = hp_draw_rows();
    assert_eq!((draws[0].u, draws[0].v), UPPER_UV);
    assert_eq!((draws[1].u, draws[1].v), LOWER_UV);
    for scale in [1, 2, 3] {
        let layout = chest_view::layout(854, 480, scale);
        let s = scale as f32;
        assert_eq!(layout.panel.width, 176.0 * s);
        assert_eq!(layout.panel.height, 168.0 * s);
        assert_eq!(layout.upper.x, layout.panel.x + draws[0].dx as f32 * s);
        assert_eq!(layout.upper.y, layout.panel.y + draws[0].dy as f32 * s);
        assert_eq!(layout.upper.width, draws[0].w as f32 * s);
        assert_eq!(layout.upper.height, draws[0].h as f32 * s);
        assert_eq!(layout.lower.x, layout.panel.x + draws[1].dx as f32 * s);
        assert_eq!(layout.lower.y, layout.panel.y + draws[1].dy as f32 * s);
        assert_eq!(layout.lower.width, draws[1].w as f32 * s);
        assert_eq!(layout.lower.height, draws[1].h as f32 * s);
        for (slot, x, y) in chest_slot_rows() {
            let rect = layout.slots[slot];
            assert_eq!(rect.x, layout.panel.x + x as f32 * s, "slot {slot}");
            assert_eq!(rect.y, layout.panel.y + y as f32 * s, "slot {slot}");
        }
    }
}

#[test]
fn all_63_container_indexes_route_to_their_native_slot() {
    // Chest slots 0..26 hold distinct supported ids so each pickup is
    // identifiable; the native registry does not contain every small id.
    const IDS: [u16; 27] = [
        1, 3, 4, 5, 12, 13, 14, 15, 17, 18, 22, 24, 35, 41, 42, 45, 47, 48, 49, 50, 56, 57, 58, 61,
        72, 80, 82,
    ];
    let items = IDS
        .iter()
        .enumerate()
        .map(|(slot, id)| item_tag(slot, *id as i16, 1))
        .collect();
    let mut view = ChestView::open(&chest_tag([0, 64, 0], items)).unwrap();
    let mut inventory = Inventory::new();
    for (index, id) in IDS.iter().enumerate() {
        assert!(view.click(&mut inventory, index, false, false).unwrap());
        assert_eq!(view.cursor(), Some(stack(*id, 1)));
        assert!(view.click(&mut inventory, index, false, false).unwrap());
        assert_eq!(view.cursor(), None, "chest slot {index}");
    }
    for index in 27..63 {
        let player_slot = if index < 54 { index - 18 } else { index - 54 };
        inventory.set_slot(player_slot, Some(stack(3, 1))).unwrap();
        assert!(view.click(&mut inventory, index, false, false).unwrap());
        assert_eq!(view.cursor(), Some(stack(3, 1)), "container {index}");
        assert_eq!(inventory.stack_at(player_slot).unwrap(), None);
        assert!(view.click(&mut inventory, index, false, false).unwrap());
        assert_eq!(inventory.stack_at(player_slot).unwrap(), Some(stack(3, 1)));
    }
}

#[test]
fn close_policy_returns_the_cursor_then_commits_the_tile() {
    let position = [3, 70, 4];
    let mut runtime = ChestRuntime::default();
    runtime.ensure(position).unwrap();
    let mut view = runtime.open(position).unwrap();
    let mut inventory = Inventory::new();
    inventory.set_slot(9, Some(stack(3, 5))).unwrap();
    // Pick the stack up from player slot 9 (container 27) and place it in the
    // chest, then pick another stack to hold the cursor.
    assert!(view.click(&mut inventory, 27, false, false).unwrap());
    assert!(view.click(&mut inventory, 0, false, false).unwrap());
    inventory.set_slot(9, Some(stack(4, 1))).unwrap();
    assert!(view.click(&mut inventory, 27, false, false).unwrap());
    // A held cursor blocks the commit; returning it first succeeds.
    assert!(view.close().is_err());
    assert!(view.return_cursor(&mut inventory));
    runtime.commit(position, &view).unwrap();
    let reopened = runtime.open(position).unwrap();
    assert_eq!(reopened.chest()[0], Some(stack(3, 5)));
    assert!(
        inventory
            .slots()
            .iter()
            .flatten()
            .any(|held| *held == stack(4, 1))
    );
}

#[test]
fn full_inventory_keeps_the_cursor_and_leaves_the_tile_uncommitted() {
    let position = [0, 64, 0];
    let mut runtime = ChestRuntime::default();
    runtime.ensure(position).unwrap();
    let mut view = runtime.open(position).unwrap();
    let mut inventory = Inventory::new();
    inventory.set_slot(9, Some(stack(3, 1))).unwrap();
    assert!(view.click(&mut inventory, 27, false, false).unwrap());
    for slot in 0..36 {
        inventory.set_slot(slot, Some(stack(1, 64))).unwrap();
    }
    assert!(!view.return_cursor(&mut inventory));
    assert_eq!(view.cursor(), Some(stack(3, 1)));
    // Nothing can be committed while the cursor is held.
    assert!(view.close().is_err());
    let reopened = runtime.open(position).unwrap();
    assert!(reopened.chest().iter().all(Option::is_none));
}

#[test]
fn focus_loss_returns_the_cursor_and_commits_before_closing() {
    let position = [1, 64, 1];
    let mut runtime = ChestRuntime::default();
    runtime.ensure(position).unwrap();
    let mut view = runtime.open(position).unwrap();
    let mut inventory = Inventory::new();
    inventory.set_slot(9, Some(stack(3, 4))).unwrap();
    inventory.set_slot(10, Some(stack(4, 2))).unwrap();
    // Leave one stack in the chest, carry the other.
    assert!(view.click(&mut inventory, 27, false, false).unwrap());
    assert!(view.click(&mut inventory, 0, false, false).unwrap());
    assert!(view.click(&mut inventory, 28, false, false).unwrap());
    assert_eq!(view.cursor(), Some(stack(4, 2)));
    assert!(view.focus_lost(&mut inventory));
    assert_eq!(view.cursor(), None);
    assert!(
        inventory
            .slots()
            .iter()
            .flatten()
            .any(|held| *held == stack(4, 2))
    );
    runtime.commit(position, &view).unwrap();
    let reopened = runtime.open(position).unwrap();
    assert_eq!(reopened.chest()[0], Some(stack(3, 4)));
    assert!(matches!(empty_chest(position), Tag::Compound(_)));
}
