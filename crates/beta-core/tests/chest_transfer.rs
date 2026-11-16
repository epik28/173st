mod items {
    pub use beta_core::items::*;
}
#[path = "../src/chest_transfer.rs"]
mod chest_transfer;
use chest_transfer::ChestContainer;
use items::ItemStack;
fn s(id: u16, count: u8, damage: u16) -> Option<ItemStack> {
    Some(ItemStack::new(id, count, damage).unwrap())
}
#[test]
fn reverse_player_order_and_merge_before_empty() {
    let mut c = ChestContainer::default();
    c.chest[0] = s(1, 20, 0);
    c.player[8] = s(1, 60, 0);
    assert!(c.shift_click(0));
    assert_eq!(c.player[8], s(1, 64, 0));
    assert_eq!(c.player[7], s(1, 16, 0));
    assert_eq!(c.chest[0], None);
}
#[test]
fn forward_chest_order_and_partial_full() {
    let mut c = ChestContainer::default();
    c.player[0] = s(1, 20, 0);
    c.chest.fill(s(3, 64, 0));
    c.chest[26] = s(1, 60, 0);
    assert!(c.shift_click(54));
    assert_eq!(c.chest[26], s(1, 64, 0));
    assert_eq!(c.player[0], s(1, 16, 0));
}
#[test]
fn full_and_invalid_leave_state_unchanged() {
    let mut c = ChestContainer::default();
    c.chest[0] = s(1, 20, 0);
    c.player.fill(s(3, 64, 0));
    let before = c.clone();
    assert!(!c.shift_click(0));
    assert!(!c.shift_click(63));
    assert!(!c.shift_click(1));
    assert_eq!(c, before);
}
