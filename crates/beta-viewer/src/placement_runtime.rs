//! Placement for the supported inventory items.
//!
//! Full-cube items keep their accepted metadata variants. The special IDs
//! below are the BLOCK-ORIENT-003 captured block items whose native placement
//! rule is implemented in `beta_core::block::edit`; stairs (53/67) stay out
//! because their orientation needs the player yaw, which this call site does
//! not carry.
use beta_core::items::{Inventory, ItemStack};

pub fn selected_block(inventory: &Inventory) -> Option<(u8, u8)> {
    let stack = inventory.selected_stack()?;
    match (stack.id(), stack.damage()) {
        (
            id @ (1
            | 3..=5
            | 14
            | 15
            | 22
            | 24
            | 41
            | 42
            | 45
            | 47
            | 48
            | 49
            | 56..=58
            | 80
            | 82
            | 87
            | 89),
            0,
        ) => Some((id as u8, 0)),
        (17, data @ 0..=3) | (35, data @ 0..=15) => Some((stack.id() as u8, data as u8)),
        // Slab variants 0..=2 are the captured native damages.
        (44, data @ 0..=2) => Some((44, data as u8)),
        (
            id @ (27 | 28 | 54 | 60 | 64 | 65 | 66 | 70 | 71 | 72 | 75 | 76 | 78 | 81 | 85 | 90),
            0,
        ) => Some((id as u8, 0)),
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
    fn lapis_and_bookshelf_place_like_original() {
        let mut count = 0;
        for row in include_str!("../../../tests/fixtures/safe_cube_placement/native.tsv")
            .lines()
            .filter(|row| row.starts_with("block_22_") || row.starts_with("block_47_"))
        {
            let f: Vec<_> = row.split('\t').collect();
            let id: u16 = f[1].parse().unwrap();
            let mut inventory = Inventory::new();
            inventory
                .set_slot(0, Some(ItemStack::new(id, 4, 0).unwrap()))
                .unwrap();
            assert_eq!(selected_block(&inventory), Some((id as u8, 0)));
            assert_eq!(f[4], "true");
            assert_eq!(f[6], format!("{id}:0"));
            consume_selected(&mut inventory);
            assert_eq!(
                inventory.selected_stack().unwrap().count().to_string(),
                f[8]
            );
            count += 1;
        }
        assert_eq!(count, 12);
    }
    #[test]
    fn supported_additional_cubes_place_and_consume_like_native() {
        let mut cases = 0;
        for line in include_str!("../../../tests/fixtures/cube_placement/native.tsv")
            .lines()
            .filter(|line| !line.starts_with('#'))
        {
            let f: Vec<_> = line.split('\t').collect();
            let id: u16 = f[1].parse().unwrap();
            if matches!(id, 20 | 88) {
                continue;
            }
            let mut inventory = Inventory::new();
            inventory
                .set_slot(0, Some(ItemStack::new(id, 4, 0).unwrap()))
                .unwrap();
            assert_eq!(selected_block(&inventory), Some((id as u8, 0)), "{line}");
            assert_eq!(f[4], "true");
            assert_eq!(f[6], format!("{id}:0"));
            consume_selected(&mut inventory);
            assert_eq!(
                inventory.selected_stack().unwrap().count().to_string(),
                f[8]
            );
            cases += 1;
        }
        assert_eq!(cases, 72);
        for line in include_str!("../../../tests/fixtures/cube_placement/native.tsv")
            .lines()
            .filter(|line| line.starts_with("#max_stack\t"))
        {
            let f: Vec<_> = line.split('\t').collect();
            let id: u16 = f[1].parse().unwrap();
            if matches!(id, 20 | 88) {
                continue;
            }
            let stack = ItemStack::new(id, 64, 0).unwrap();
            assert_eq!(stack.max_stack().to_string(), f[2]);
            assert!(crate::inventory_screen::item_atlas(id).is_ok());
        }
    }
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

    #[test]
    fn captured_special_items_select_and_keep_their_variants() {
        let mut inventory = Inventory::new();
        for (slot, id, damage, expected) in [
            (0, 44, 0, Some((44, 0))),
            (1, 44, 2, Some((44, 2))),
            (2, 44, 3, None),
            (3, 65, 0, Some((65, 0))),
            (4, 27, 0, Some((27, 0))),
            (5, 76, 0, Some((76, 0))),
            (6, 85, 0, Some((85, 0))),
            (7, 53, 0, None),
            (8, 50, 0, None),
        ] {
            inventory
                .set_slot(slot as usize, Some(ItemStack::new(id, 2, damage).unwrap()))
                .unwrap();
            inventory.select_hotbar(slot).unwrap();
            assert_eq!(selected_block(&inventory), expected, "item {id}:{damage}");
        }
    }

    #[test]
    fn native_item_block_variants_select_and_consume_the_captured_stack() {
        let fixture = include_str!("../../../tests/fixtures/block-placement/variants-native.tsv");
        let mut rows = 0;
        for line in fixture.lines().filter(|line| !line.starts_with('#')) {
            let row: Vec<_> = line.split('\t').collect();
            assert_eq!(row.len(), 11);
            let id: u16 = row[1].parse().unwrap();
            let damage: u16 = row[2].parse().unwrap();
            assert_eq!(row[4], "true", "{}", row[0]);
            let mut inventory = Inventory::new();
            inventory
                .set_slot(0, Some(ItemStack::new(id, 4, damage).unwrap()))
                .unwrap();
            assert_eq!(
                selected_block(&inventory),
                Some((id as u8, damage as u8)),
                "{}",
                row[0]
            );
            consume_selected(&mut inventory);
            let remaining = inventory.selected_stack().unwrap();
            assert_eq!(remaining.count().to_string(), row[8], "{}", row[0]);
            assert_eq!(remaining.damage().to_string(), row[10], "{}", row[0]);
            rows += 1;
        }
        assert_eq!(rows, 3);
    }

    #[test]
    fn ore_stacks_match_native_placement_and_consumption() {
        let mut cases = 0;
        for line in include_str!("../../../tests/fixtures/ore_placement/native.tsv")
            .lines()
            .filter(|line| !line.starts_with('#'))
        {
            let fields: Vec<_> = line.split('\t').collect();
            let id: u16 = fields[1].parse().unwrap();
            let mut inventory = Inventory::new();
            inventory
                .set_slot(0, Some(ItemStack::new(id, 4, 0).unwrap()))
                .unwrap();
            assert_eq!(selected_block(&inventory), Some((id as u8, 0)));
            assert_eq!(fields[4], "true");
            assert_eq!(fields[6], format!("{id}:0"));
            consume_selected(&mut inventory);
            assert_eq!(
                inventory.selected_stack().unwrap().count().to_string(),
                fields[8]
            );
            cases += 1;
        }
        assert_eq!(cases, 12);
    }

    #[test]
    fn captured_special_states_stay_inside_accepted_registry_domains() {
        let fixture = include_str!("../../../tests/fixtures/block_orient/native.tsv");
        let mut accepted = 0;
        for line in fixture.lines().filter(|line| !line.starts_with('#')) {
            let fields: Vec<_> = line.split('\t').collect();
            if fields[8] != "true" {
                continue;
            }
            let item: u8 = fields[1].parse().unwrap();
            let (id, metadata) = fields[9].split_once(':').unwrap();
            assert_eq!(id.parse::<u8>().unwrap(), item, "{line}");
            assert!(
                beta_view::classify(item).accepts_metadata(metadata.parse().unwrap()),
                "{line}"
            );
            accepted += 1;
        }
        assert_eq!(accepted, 1118);
        for id in [1_u8, 12] {
            assert!(matches!(
                beta_view::classify(id),
                beta_view::BlockRenderClass::FullCube
            ));
        }
    }
}
