mod items {
    pub use beta_core::items::*;
}
#[path = "../src/chest_session.rs"]
mod chest_session;
use chest_session::ChestSession;
use items::{Inventory, ItemStack};
fn s(id: u16, count: u8, damage: u16) -> Option<ItemStack> {
    Some(ItemStack::new(id, count, damage).unwrap())
}
#[test]
fn split_and_place_across_inventory_boundaries() {
    let mut c = ChestSession::default();
    let mut p = Inventory::new();
    c.chest[0] = s(1, 9, 0);
    assert!(c.click(&mut p, 0, true));
    assert_eq!(c.cursor, s(1, 5, 0));
    assert_eq!(c.chest[0], s(1, 4, 0));
    assert!(c.click(&mut p, 54, true));
    assert_eq!(c.cursor, s(1, 4, 0));
    assert_eq!(p.stack_at(0).unwrap(), s(1, 1, 0));
}
#[test]
fn native_right_click_swaps_different_stacks() {
    let mut c = ChestSession {
        cursor: s(1, 20, 0),
        ..Default::default()
    };
    let mut p = Inventory::new();
    p.set_slot(9, s(3, 4, 0)).unwrap();
    assert!(c.click(&mut p, 27, true));
    assert_eq!(c.cursor, s(3, 4, 0));
    assert_eq!(p.stack_at(9).unwrap(), s(1, 20, 0));
}
#[test]
fn full_and_invalid_are_noop() {
    let mut c = ChestSession {
        cursor: s(1, 20, 0),
        ..Default::default()
    };
    let mut p = Inventory::new();
    c.chest[26] = s(1, 64, 0);
    let before = c.clone();
    assert!(!c.click(&mut p, 26, true));
    assert!(!c.click(&mut p, 63, false));
    assert_eq!(c, before);
}
