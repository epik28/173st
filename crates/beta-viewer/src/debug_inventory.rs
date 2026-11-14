//! Explicit, in-memory test loadout for the development viewer.
use beta_core::items::{Inventory, ItemStack};

/// Select a temporary loadout only when the caller has explicitly opted in.
pub fn choose(saved: Inventory, enabled: bool) -> Inventory {
    if !enabled {
        return saved;
    }
    let mut inventory = Inventory::new();
    // Hotbar: building materials, tools, seeds and food. Remaining slots can
    // be reached through E and moved onto the hotbar.
    let stacks: &[(u16, u8, u16)] = &[
        (1, 64, 0),
        (3, 64, 0),
        (4, 64, 0),
        (17, 64, 0),
        (270, 1, 0),
        (269, 1, 0),
        (290, 1, 0),
        (295, 64, 0),
        (297, 1, 0),
        (35, 64, 0),
        (17, 64, 1),
        (17, 64, 2),
        (35, 64, 14),
        (274, 1, 0),
        (273, 1, 0),
        (275, 1, 0),
        (291, 1, 0),
        (260, 1, 0),
        (320, 1, 0),
        (357, 8, 0),
        (263, 16, 0),
        (265, 16, 0),
        (296, 16, 0),
        (338, 16, 0),
        (287, 16, 0),
    ];
    for (slot, &(id, count, damage)) in stacks.iter().enumerate() {
        inventory
            .set_slot(
                slot,
                Some(ItemStack::new(id, count, damage).expect("valid debug loadout")),
            )
            .expect("debug slot fits");
    }
    inventory
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opt_in_loadout_and_default_saved_inventory() {
        let mut saved = Inventory::new();
        saved
            .set_slot(5, Some(ItemStack::new(351, 7, 3).unwrap()))
            .unwrap();
        saved.select_hotbar(5).unwrap();
        assert_eq!(choose(saved.clone(), false), saved);
        let debug = choose(saved, true);
        assert_eq!(debug.selected_hotbar(), 0);
        for (slot, id) in [(0, 1), (4, 270), (6, 290), (7, 295), (8, 297), (19, 357)] {
            assert_eq!(debug.stack_at(slot).unwrap().unwrap().id(), id);
        }
        assert_eq!(debug.stack_at(20).unwrap().unwrap().id(), 263);
        for (slot, id) in [(21, 265), (22, 296), (23, 338), (24, 287)] {
            assert_eq!(debug.stack_at(slot).unwrap().unwrap().id(), id);
        }
        assert_eq!(debug.stack_at(25).unwrap(), None);
    }
}
