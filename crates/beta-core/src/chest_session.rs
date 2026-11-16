//! Headless ordinary clicks for a single chest and player inventory.
//! Container slots 0..26 chest, 27..53 player 9..35, 54..62 hotbar.
//! Cursor ownership stays here; closing, drops, shift clicks, NBT extensions,
//! double chests and viewer integration are deliberately outside this adapter.
use crate::items::{Inventory, ItemStack};
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChestSession {
    pub chest: [Option<ItemStack>; 27],
    pub cursor: Option<ItemStack>,
}
impl ChestSession {
    fn target(&self, player: &Inventory, index: usize) -> Option<Option<ItemStack>> {
        match index {
            0..27 => Some(self.chest[index]),
            27..54 => player.stack_at(index - 18).ok(),
            54..63 => player.stack_at(index - 54).ok(),
            _ => None,
        }
    }
    fn set(&mut self, player: &mut Inventory, index: usize, item: Option<ItemStack>) {
        match index {
            0..27 => self.chest[index] = item,
            27..54 => {
                player.set_slot(index - 18, item).expect("valid slot");
            }
            54..63 => {
                player.set_slot(index - 54, item).expect("valid slot");
            }
            _ => unreachable!(),
        }
    }
    pub fn click(&mut self, player: &mut Inventory, index: usize, right: bool) -> bool {
        let Some(target) = self.target(player, index) else {
            return false;
        };
        let before = (self.cursor, target);
        match (self.cursor, target) {
            (None, None) => {}
            (None, Some(mut slot)) => {
                let amount = if right {
                    slot.count().div_ceil(2)
                } else {
                    slot.count()
                };
                let picked = slot.split(amount).expect("available");
                self.cursor = Some(picked);
                self.set(
                    player,
                    index,
                    if slot.count() == 0 { None } else { Some(slot) },
                );
            }
            (Some(mut held), None) => {
                let amount = if right { 1 } else { held.count() };
                let placed = held.split(amount).expect("available");
                self.cursor = if held.count() == 0 { None } else { Some(held) };
                self.set(player, index, Some(placed));
            }
            (Some(mut held), Some(slot))
                if held.id() == slot.id() && held.damage() == slot.damage() =>
            {
                let amount =
                    (if right { 1 } else { held.count() }).min(slot.max_stack() - slot.count());
                if amount > 0 {
                    let _ = held.split(amount).expect("available");
                    self.set(
                        player,
                        index,
                        Some(
                            ItemStack::new(slot.id(), slot.count() + amount, slot.damage())
                                .expect("valid count"),
                        ),
                    );
                    self.cursor = if held.count() == 0 { None } else { Some(held) };
                }
            }
            (Some(held), Some(slot)) => {
                self.set(player, index, Some(held));
                self.cursor = Some(slot);
            }
        }
        before != (self.cursor, self.target(player, index).expect("valid slot"))
    }
}
