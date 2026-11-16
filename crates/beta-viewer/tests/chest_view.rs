#[path = "../src/chest_view.rs"]
mod chest_view;
use beta_core::{
    items::{Inventory, ItemStack},
    nbt::{Tag, TagType},
};
use chest_view::{ChestView, ChestViewError};
fn chest(extra: bool) -> Tag {
    let mut item = vec![
        ("Slot".into(), Tag::Byte(0)),
        ("id".into(), Tag::Short(1)),
        ("Count".into(), Tag::Byte(9)),
        ("Damage".into(), Tag::Short(0)),
    ];
    if extra {
        item.push(("FutureItem".into(), Tag::String("untouched".into())))
    }
    Tag::Compound(vec![
        ("id".into(), Tag::String("Chest".into())),
        ("x".into(), Tag::Int(1)),
        ("y".into(), Tag::Int(64)),
        ("z".into(), Tag::Int(2)),
        (
            "Items".into(),
            Tag::List {
                element_type: TagType::Compound,
                values: vec![Tag::Compound(item)],
            },
        ),
        ("FutureTile".into(), Tag::Int(123)),
    ])
}
#[test]
fn ordinary_click_transfer_updates_tag_and_preserves_tile_extension() {
    let mut view = ChestView::open(&chest(false)).unwrap();
    let mut inv = Inventory::new();
    assert!(view.click(&mut inv, 0, false, false).unwrap());
    assert!(matches!(
        view.clone().close(),
        Err(ChestViewError::CursorHeld)
    ));
    assert!(view.click(&mut inv, 54, false, false).unwrap());
    assert_eq!(
        inv.stack_at(0).unwrap(),
        Some(ItemStack::new(1, 9, 0).unwrap())
    );
    let result = view.close().unwrap();
    let Tag::Compound(fields) = result else {
        panic!()
    };
    assert!(fields.contains(&("FutureTile".into(), Tag::Int(123))));
}
#[test]
fn loss_of_unknown_item_extension_rejects_without_mutating_state() {
    let source = chest(true);
    let mut view = ChestView::open(&source).unwrap();
    let before = view.tile().clone();
    let mut inv = Inventory::new();
    let player = inv.clone();
    assert!(matches!(
        view.click(&mut inv, 0, false, false),
        Err(ChestViewError::Chest(_))
    ));
    assert_eq!(view.tile(), &before);
    assert_eq!(inv, player);
    assert_eq!(view.cursor(), None);
    assert_eq!(view.chest()[0], Some(ItemStack::new(1, 9, 0).unwrap()));
}
#[test]
fn shift_click_preserves_inventory_selection_and_rejects_held_cursor() {
    let mut view = ChestView::open(&chest(false)).unwrap();
    let mut inv = Inventory::new();
    inv.select_hotbar(3).unwrap();
    assert!(view.click(&mut inv, 0, false, true).unwrap());
    assert_eq!(
        inv.stack_at(8).unwrap(),
        Some(ItemStack::new(1, 9, 0).unwrap())
    );
    assert_eq!(inv.selected_hotbar(), 3);
    assert!(view.click(&mut inv, 62, false, false).unwrap());
    let old = inv.clone();
    assert!(matches!(
        view.click(&mut inv, 0, false, true),
        Err(ChestViewError::ShiftWhileHolding)
    ));
    assert_eq!(inv, old);
}
#[test]
fn native_geometry_maps_slots_and_boundaries() {
    let layout = chest_view::layout(800, 600, 2);
    assert_eq!(layout.panel.width, 352.0);
    assert_eq!(layout.panel.height, 336.0);
    for i in 0..63 {
        let r = layout.slots[i];
        assert_eq!(chest_view::hit_test(&layout, r.x + 1.0, r.y + 1.0), Some(i));
    }
    assert_eq!(layout.lower.y, layout.upper.y + 142.0);
    assert_eq!(chest_view::hit_test(&layout, -1.0, -1.0), None);
}
