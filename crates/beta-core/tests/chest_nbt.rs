mod items {
    pub use beta_core::items::*;
}
mod nbt {
    pub use beta_core::nbt::*;
}
#[path = "../src/chest_nbt.rs"]
mod chest_nbt;
use beta_core::{
    items::ItemStack,
    nbt::{Tag, TagType},
};
fn stack(slot: i8, id: i16, count: i8, damage: i16, extra: bool) -> Tag {
    let mut fields = vec![
        ("Slot".into(), Tag::Byte(slot)),
        ("id".into(), Tag::Short(id)),
        ("Count".into(), Tag::Byte(count)),
        ("Damage".into(), Tag::Short(damage)),
    ];
    if extra {
        fields.push(("Extension".into(), Tag::Long(42)))
    }
    Tag::Compound(fields)
}
fn chest(entries: Vec<Tag>) -> Tag {
    Tag::Compound(vec![
        ("id".into(), Tag::String("Chest".into())),
        ("x".into(), Tag::Int(-7)),
        ("y".into(), Tag::Int(80)),
        ("z".into(), Tag::Int(33)),
        (
            "Items".into(),
            Tag::List {
                element_type: TagType::Compound,
                values: entries,
            },
        ),
        ("Future".into(), Tag::Int(99)),
    ])
}
#[test]
fn preserves_extensions_and_adds_items() {
    let source = chest(vec![stack(0, 1, 5, 0, true), stack(26, 17, 2, 3, false)]);
    let mut parsed = chest_nbt::read(&source).unwrap();
    assert_eq!(parsed.pos, [-7, 80, 33]);
    parsed.slots[0] = Some(ItemStack::new(1, 7, 0).unwrap());
    parsed.slots[13] = Some(ItemStack::new(35, 3, 14).unwrap());
    let updated = chest_nbt::with_items(&source, &parsed).unwrap();
    assert_eq!(chest_nbt::read(&updated).unwrap(), parsed);
    let Tag::Compound(fields) = updated else {
        panic!()
    };
    assert!(fields.contains(&("Future".into(), Tag::Int(99))));
    let Tag::List { values, .. } = &fields.iter().find(|(name, _)| name == "Items").unwrap().1
    else {
        panic!()
    };
    let Tag::Compound(item) = &values[0] else {
        panic!()
    };
    assert!(item.contains(&("Extension".into(), Tag::Long(42))));
}
#[test]
fn rejects_removal_and_replacement_with_extensions() {
    let source = chest(vec![stack(0, 17, 1, 1, true)]);
    let mut parsed = chest_nbt::read(&source).unwrap();
    for value in [
        None,
        Some(ItemStack::new(17, 1, 2).unwrap()),
        Some(ItemStack::new(1, 1, 0).unwrap()),
    ] {
        parsed.slots[0] = value;
        assert!(chest_nbt::with_items(&source, &parsed).is_err());
    }
}
#[test]
fn rejects_bad_slot_duplicate_and_unknown_items() {
    for entries in [
        vec![stack(-1, 1, 1, 0, false)],
        vec![stack(27, 1, 1, 0, false)],
        vec![stack(0, 1, 1, 0, false), stack(0, 1, 1, 0, false)],
        vec![stack(0, 400, 1, 0, false)],
        vec![stack(0, 1, 0, 0, false)],
    ] {
        assert!(chest_nbt::read(&chest(entries)).is_err());
    }
}
#[test]
fn accepts_native_empty_list_and_rejects_wrong_identity_and_coordinates() {
    let mut source = chest(vec![]);
    let Tag::Compound(fields) = &mut source else {
        panic!()
    };
    let items = fields.iter_mut().find(|(name, _)| name == "Items").unwrap();
    items.1 = Tag::List {
        element_type: TagType::End,
        values: vec![],
    };
    let mut parsed = chest_nbt::read(&source).unwrap();
    parsed.pos[0] += 1;
    assert!(chest_nbt::with_items(&source, &parsed).is_err());
    let Tag::Compound(fields) = &mut source else {
        panic!()
    };
    fields[0].1 = Tag::String("Furnace".into());
    assert!(chest_nbt::read(&source).is_err());
}
