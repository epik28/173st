use beta_core::{
    chest_nbt,
    items::{Inventory, ItemStack},
    nbt::{Tag, TagType},
};
use beta_viewer::{
    chest_runtime::{ChestRuntime, ChestRuntimeError, MAX_CHESTS, empty_chest},
    chest_view::ChestView,
};

fn item_tag(slot: usize, id: i16, count: i8, extra: bool) -> Tag {
    let mut fields = vec![
        ("Slot".into(), Tag::Byte(slot as i8)),
        ("id".into(), Tag::Short(id)),
        ("Count".into(), Tag::Byte(count)),
        ("Damage".into(), Tag::Short(0)),
    ];
    if extra {
        fields.push(("FutureItem".into(), Tag::String("untouched".into())));
    }
    Tag::Compound(fields)
}

fn chest_tag(pos: [i32; 3], items: Vec<Tag>, extra_tile: bool) -> Tag {
    let mut fields = vec![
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
    ];
    if extra_tile {
        fields.push(("FutureTile".into(), Tag::Int(123)));
    }
    Tag::Compound(fields)
}

fn stack(id: u16, count: u8) -> ItemStack {
    ItemStack::new(id, count, 0).unwrap()
}

#[test]
fn empty_chest_is_a_valid_empty_native_tile() {
    let tag = empty_chest([1, 64, -2]);
    let chest = chest_nbt::read(&tag).unwrap();
    assert_eq!(chest.pos, [1, 64, -2]);
    assert!(chest.slots.iter().all(Option::is_none));
    let Tag::Compound(fields) = &tag else {
        panic!("empty chest must be a compound")
    };
    assert!(fields.contains(&("id".into(), Tag::String("Chest".into()))));
}

#[test]
fn ensure_creates_only_when_absent() {
    let mut runtime = ChestRuntime::new();
    assert!(runtime.is_empty());
    runtime.ensure([0, 64, 0]).unwrap();
    assert_eq!(runtime.len(), 1);
    runtime.ensure([0, 64, 0]).unwrap();
    assert_eq!(runtime.len(), 1);
}

#[test]
fn ensure_keeps_an_existing_chest_with_items() {
    let pos = [2, 64, 2];
    let mut runtime = ChestRuntime::new();
    runtime.ensure(pos).unwrap();
    let tag = chest_tag(pos, vec![item_tag(0, 1, 2, false)], false);
    runtime
        .commit(pos, &ChestView::open(&tag).unwrap())
        .unwrap();
    runtime.ensure(pos).unwrap();
    assert_eq!(
        runtime.open(pos).unwrap().chest()[0],
        Some(stack(1, 2)),
        "ensure must not reset a registered chest"
    );
}

#[test]
fn capacity_evicts_a_pristine_chest() {
    let mut runtime = ChestRuntime::new();
    for x in 0..MAX_CHESTS as i32 {
        runtime.ensure([x, 64, 0]).unwrap();
    }
    assert_eq!(runtime.len(), MAX_CHESTS);
    runtime.ensure([8, 64, 0]).unwrap();
    assert_eq!(runtime.len(), MAX_CHESTS);
    // The lexicographically first pristine chest was evicted.
    assert_eq!(
        runtime.open([0, 64, 0]).err(),
        Some(ChestRuntimeError::NotRegistered)
    );
    assert!(runtime.open([8, 64, 0]).is_ok());
}

#[test]
fn capacity_rejects_when_every_chest_holds_an_item() {
    let mut runtime = ChestRuntime::new();
    for x in 0..MAX_CHESTS as i32 {
        let pos = [x, 64, 0];
        runtime.ensure(pos).unwrap();
        let tag = chest_tag(pos, vec![item_tag(0, 1, 1, false)], false);
        runtime
            .commit(pos, &ChestView::open(&tag).unwrap())
            .unwrap();
    }
    let before = runtime.clone();
    assert_eq!(runtime.ensure([9, 64, 0]), Err(ChestRuntimeError::Capacity));
    assert_eq!(runtime, before, "a rejected ensure is atomic");
}

#[test]
fn eviction_prefers_a_pristine_chest_over_one_holding_items() {
    let kept = [5, 64, 0];
    let mut runtime = ChestRuntime::new();
    runtime.ensure(kept).unwrap();
    let tag = chest_tag(kept, vec![item_tag(0, 1, 1, false)], false);
    runtime
        .commit(kept, &ChestView::open(&tag).unwrap())
        .unwrap();
    for x in 0..MAX_CHESTS as i32 - 1 {
        runtime.ensure([x, 64, 0]).unwrap();
    }
    runtime.ensure([9, 64, 0]).unwrap();
    assert_eq!(runtime.len(), MAX_CHESTS);
    assert_eq!(
        runtime.open(kept).unwrap().chest()[0],
        Some(stack(1, 1)),
        "a chest with items must not be evicted"
    );
}

#[test]
fn open_clones_until_commit_replaces_the_tile() {
    let pos = [2, 70, -3];
    let mut runtime = ChestRuntime::new();
    runtime.ensure(pos).unwrap();
    let mut view = runtime.open(pos).unwrap();
    let mut inventory = Inventory::new();
    inventory.set_slot(0, Some(stack(1, 3))).unwrap();
    assert!(view.click(&mut inventory, 54, false, false).unwrap());
    assert!(view.click(&mut inventory, 0, false, false).unwrap());
    assert_eq!(
        runtime.open(pos).unwrap().chest()[0],
        None,
        "uncommitted edits must not reach the runtime"
    );
    runtime.commit(pos, &view).unwrap();
    assert_eq!(runtime.open(pos).unwrap().chest()[0], Some(stack(1, 3)));
}

#[test]
fn all_27_slots_round_trip() {
    let pos = [0, 0, 0];
    let items = (0..27).map(|slot| item_tag(slot, 1, 1, false)).collect();
    let tag = chest_tag(pos, items, false);
    let mut runtime = ChestRuntime::new();
    runtime.ensure(pos).unwrap();
    runtime
        .commit(pos, &ChestView::open(&tag).unwrap())
        .unwrap();
    let view = runtime.open(pos).unwrap();
    for (slot, item) in view.chest().iter().enumerate() {
        assert_eq!(*item, Some(stack(1, 1)), "slot {slot}");
    }
}

#[test]
fn unknown_tile_fields_and_item_extensions_survive_a_round_trip() {
    let pos = [4, 66, 8];
    let tag = chest_tag(
        pos,
        vec![item_tag(0, 1, 1, true), item_tag(1, 3, 2, false)],
        true,
    );
    let mut runtime = ChestRuntime::new();
    runtime.ensure(pos).unwrap();
    let mut view = ChestView::open(&tag).unwrap();
    runtime.commit(pos, &view).unwrap();
    // Move the ordinary item; the extended item keeps its slot and identity.
    let mut inventory = Inventory::new();
    assert!(view.click(&mut inventory, 1, false, false).unwrap());
    assert!(view.click(&mut inventory, 2, false, false).unwrap());
    runtime.commit(pos, &view).unwrap();
    let reopened = runtime.open(pos).unwrap();
    let Tag::Compound(fields) = reopened.tile() else {
        panic!("chest tile is a compound")
    };
    assert!(fields.contains(&("FutureTile".into(), Tag::Int(123))));
    let Tag::List { values, .. } = &fields
        .iter()
        .find(|(key, _)| key == "Items")
        .expect("Items")
        .1
    else {
        panic!("Items is a list")
    };
    let Tag::Compound(item) = &values[0] else {
        panic!("item is a compound")
    };
    assert!(item.contains(&("FutureItem".into(), Tag::String("untouched".into()))));
}

#[test]
fn commit_refuses_a_held_cursor_and_a_foreign_view() {
    let pos = [0, 64, 0];
    let mut runtime = ChestRuntime::new();
    assert_eq!(
        runtime.commit(pos, &ChestView::open(&empty_chest(pos)).unwrap()),
        Err(ChestRuntimeError::NotRegistered)
    );
    runtime.ensure(pos).unwrap();
    let tag = chest_tag(pos, vec![item_tag(0, 1, 1, false)], false);
    let mut view = ChestView::open(&tag).unwrap();
    let mut inventory = Inventory::new();
    assert!(view.click(&mut inventory, 0, false, false).unwrap());
    let before = runtime.clone();
    assert!(matches!(
        runtime.commit(pos, &view),
        Err(ChestRuntimeError::InvalidSource(_))
    ));
    assert_eq!(runtime, before);

    let other = [1, 64, 0];
    runtime.ensure(other).unwrap();
    let foreign = ChestView::open(&chest_tag(other, vec![], false)).unwrap();
    assert!(matches!(
        runtime.commit(pos, &foreign),
        Err(ChestRuntimeError::InvalidSource(_))
    ));

    assert!(view.return_cursor(&mut inventory));
    runtime.commit(pos, &view).unwrap();
}

#[test]
fn open_rejects_unregistered_positions() {
    let mut runtime = ChestRuntime::default();
    assert_eq!(MAX_CHESTS, 8);
    assert_eq!(
        runtime.open([0, 0, 0]).err(),
        Some(ChestRuntimeError::NotRegistered)
    );
}
