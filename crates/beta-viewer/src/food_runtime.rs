//! Selected-slot native food use in the disposable viewer inventory.
use beta_core::{
    fall_damage::UnarmoredHealth,
    food::use_food,
    items::{Inventory, ItemStack},
};

/// Targets whose native block interaction was observed to decline activation
/// before the held food is used. Unknown block states remain unsupported.
pub fn passive_target(target: Option<(u8, u8)>) -> bool {
    match target {
        None => true,
        Some((id, metadata)) if metadata <= 15 => matches!(
            id,
            1 | 2
                | 3
                | 4
                | 5
                | 12
                | 13
                | 14
                | 15
                | 17
                | 18
                | 20
                | 24
                | 31
                | 35
                | 41
                | 42
                | 44
                | 45
                | 48
                | 49
                | 50
                | 56
                | 57
                | 60
                | 73
                | 74
                | 78
                | 79
                | 80
                | 81
                | 82
                | 86
                | 87
                | 88
                | 89
                | 91
        ),
        _ => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoodTarget {
    Miss,
    Block { id: u8, metadata: u8 },
    Unsupported,
}

/// Returns `None` for a non-food item or unsupported state. Updates are atomic.
pub fn use_selected_food(inventory: &mut Inventory, health: &mut UnarmoredHealth) -> Option<()> {
    let index = usize::from(inventory.selected_hotbar());
    let stack = inventory.stack_at(index).ok()??;
    let result = use_food(
        stack.id(),
        stack.count(),
        u8::try_from(health.health).ok()?,
        u16::try_from(health.hurt_timer).ok()?,
        u16::try_from(health.max_hurt_timer).ok()?,
    )?;
    let replacement = if result.returned_count == 0 {
        None
    } else {
        Some(ItemStack::new(result.returned_id, result.returned_count, 0).ok()?)
    };
    inventory.set_slot(index, replacement).ok()?;
    health.health = i32::from(result.health);
    health.hurt_timer = i32::from(result.hurt_timer);
    Some(())
}

/// Follow the native right-click order: try block activation first, then use
/// held food only when the target is known to decline activation. Returns true
/// only when the food item was actually used.
pub fn use_selected_food_after_block(
    inventory: &mut Inventory,
    health: &mut UnarmoredHealth,
    target: FoodTarget,
) -> bool {
    let may_use_food = match target {
        FoodTarget::Miss => true,
        FoodTarget::Block { id, metadata } => passive_target(Some((id, metadata))),
        FoodTarget::Unsupported => false,
    };
    if !may_use_food {
        return false;
    }
    use_selected_food(inventory, health).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn passive_block_activation_before_food_matches_native() {
        let mut count = 0;
        for row in include_str!("../../../tests/fixtures/food_passive/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<u16> = row
                .split('\t')
                .map(|value| value.parse().unwrap())
                .collect();
            assert_eq!(
                passive_target(Some((f[0] as u8, f[1] as u8))),
                f[3] == 0,
                "{row}"
            );
            assert_eq!((f[4], f[5], f[6]), (1, 14, 1), "{row}");
            count += 1;
        }
        assert_eq!(count, 2304);
        assert!(passive_target(None));
        assert!(!passive_target(Some((54, 0))));
        assert!(passive_target(Some((17, 1))));
        assert!(!passive_target(Some((17, 16))));
    }

    #[test]
    fn additional_passive_blocks_route_food_like_original() {
        let mut count = 0;
        for row in include_str!("../../../tests/fixtures/food_additional_passive/native.tsv")
            .lines()
            .skip(1)
        {
            let fields: Vec<u16> = row
                .split('\t')
                .map(|value| value.parse().unwrap())
                .collect();
            assert_eq!(
                passive_target(Some((fields[0] as u8, fields[1] as u8))),
                fields[3] == 0,
                "{row}"
            );
            assert_eq!((fields[4], fields[5], fields[6]), (1, 14, 1), "{row}");
            count += 1;
        }
        assert_eq!(count, 1248);
    }
    #[test]
    fn selected_slot_use_matches_native_controller() {
        for line in include_str!("../../../tests/fixtures/food/native_route.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<_> = line.split('\t').collect();
            let mut inventory = Inventory::new();
            inventory.select_hotbar(4).unwrap();
            inventory
                .set_slot(
                    4,
                    Some(ItemStack::new(f[0].parse().unwrap(), f[1].parse().unwrap(), 0).unwrap()),
                )
                .unwrap();
            let mut health = UnarmoredHealth {
                health: f[2].parse().unwrap(),
                previous_health: 0,
                hurt_timer: f[3].parse().unwrap(),
                max_hurt_timer: 20,
                last_damage: 0,
                hurt_animation: 0,
            };
            assert!(use_selected_food_after_block(
                &mut inventory,
                &mut health,
                FoodTarget::Miss,
            ));
            assert_eq!(health.health, f[5].parse().unwrap());
            assert_eq!(health.hurt_timer, f[6].parse().unwrap());
            let slot = inventory
                .stack_at(4)
                .unwrap()
                .map(|s| format!("{}:{}", s.id(), s.count()))
                .unwrap_or("-".into());
            assert_eq!(slot, f[7]);
        }
    }

    #[test]
    fn passive_target_food_use_matches_native_block_then_item_route() {
        let mut count = 0;
        for row in include_str!("../../../tests/fixtures/food_passive/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<u16> = row
                .split('\t')
                .map(|value| value.parse().unwrap())
                .collect();
            let mut inventory = Inventory::new();
            inventory
                .set_slot(0, Some(ItemStack::new(260, 1, 0).unwrap()))
                .unwrap();
            let mut health = UnarmoredHealth {
                health: 10,
                previous_health: 0,
                hurt_timer: 3,
                max_hurt_timer: 20,
                last_damage: 0,
                hurt_animation: 0,
            };
            let used = use_selected_food_after_block(
                &mut inventory,
                &mut health,
                FoodTarget::Block {
                    id: f[0] as u8,
                    metadata: f[1] as u8,
                },
            );
            assert_eq!(used, f[4] == 1, "{row}");
            assert_eq!(health.health, i32::from(f[5]), "{row}");
            let slot_empty = inventory.stack_at(0).unwrap().is_none();
            assert_eq!(slot_empty, f[6] == 1, "{row}");
            count += 1;
        }
        assert_eq!(count, 2304);
    }

    #[test]
    fn active_or_unknown_block_keeps_food_for_the_block_interaction() {
        let mut inventory = Inventory::new();
        inventory
            .set_slot(0, Some(ItemStack::new(260, 1, 0).unwrap()))
            .unwrap();
        let mut health = UnarmoredHealth {
            health: 10,
            previous_health: 0,
            hurt_timer: 3,
            max_hurt_timer: 20,
            last_damage: 0,
            hurt_animation: 0,
        };
        assert!(!use_selected_food_after_block(
            &mut inventory,
            &mut health,
            FoodTarget::Block {
                id: 64,
                metadata: 0,
            },
        ));
        assert!(!use_selected_food_after_block(
            &mut inventory,
            &mut health,
            FoodTarget::Block {
                id: 54,
                metadata: 0,
            },
        ));
        assert!(!use_selected_food_after_block(
            &mut inventory,
            &mut health,
            FoodTarget::Unsupported,
        ));
        assert_eq!(health.health, 10);
        assert_eq!(inventory.selected_stack().unwrap().count(), 1);
    }
}
