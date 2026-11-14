//! Placement for the currently supported full-cube inventory items.
use beta_core::items::{Inventory, ItemStack};

pub fn selected_block(inventory: &Inventory) -> Option<(u8, u8)> {
    let stack = inventory.selected_stack()?;
    match (stack.id(), stack.damage()) {
        (id @ (1 | 3..=5 | 58), 0) => Some((id as u8, 0)),
        (17, data @ 0..=2) | (35, data @ 0..=15) => Some((stack.id() as u8, data as u8)),
        _ => None,
    }
}

/// Call only after the scene edit has been published successfully.
pub fn consume_selected(inventory: &mut Inventory) {
    let Some(stack) = inventory.selected_stack() else {
        return;
    };
    let replacement = if stack.count() == 1 {
        None
    } else {
        Some(
            ItemStack::new(stack.id(), stack.count() - 1, stack.damage())
                .expect("valid reduced stack"),
        )
    };
    inventory
        .set_slot(usize::from(inventory.selected_hotbar()), replacement)
        .expect("selected hotbar slot is valid");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_respects_block_identity_and_variant() {
        let mut inventory = Inventory::new();
        for (slot, id, damage) in [
            (0, 1, 0),
            (1, 3, 0),
            (2, 4, 0),
            (3, 17, 2),
            (4, 35, 14),
            (5, 270, 0),
            (7, 5, 0),
            (8, 58, 0),
        ] {
            inventory
                .set_slot(
                    slot,
                    Some(ItemStack::new(id, 2.min(if id == 270 { 1 } else { 2 }), damage).unwrap()),
                )
                .unwrap();
        }
        for (slot, expected) in [
            (0, Some((1, 0))),
            (1, Some((3, 0))),
            (2, Some((4, 0))),
            (3, Some((17, 2))),
            (4, Some((35, 14))),
            (5, None),
            (6, None),
            (7, Some((5, 0))),
            (8, Some((58, 0))),
        ] {
            inventory.select_hotbar(slot).unwrap();
            assert_eq!(selected_block(&inventory), expected);
        }
    }
    #[test]
    fn successful_placement_consumes_one_and_preserves_variant() {
        let mut inventory = Inventory::new();
        inventory
            .set_slot(0, Some(ItemStack::new(35, 2, 14).unwrap()))
            .unwrap();
        consume_selected(&mut inventory);
        assert_eq!(
            inventory.selected_stack(),
            Some(ItemStack::new(35, 1, 14).unwrap())
        );
        consume_selected(&mut inventory);
        assert_eq!(inventory.selected_stack(), None);
    }
}
