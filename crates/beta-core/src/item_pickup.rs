//! Item-entity collision with a player's main inventory.
//!
//! Unlike the atomic `Inventory::insert` helper, the original inventory can
//! absorb part of an item entity even when no room remains for the rest.
//! This model covers inventory contents and entity removal, not sounds,
//! achievements, pickup animations, or entity physics.

use crate::items::{Inventory, ItemStack};

/// Remaining entity stack and whether the collision removed the entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PickupResult {
    pub remaining: Option<ItemStack>,
    pub removed: bool,
}

/// Apply a server-side item collision. The client-side collision is a no-op.
pub fn collide(
    inventory: &mut Inventory,
    stack: ItemStack,
    delay: i32,
    client: bool,
) -> PickupResult {
    if delay != 0 || client {
        return PickupResult {
            remaining: Some(stack),
            removed: false,
        };
    }

    let capacity: u16 = inventory
        .slots()
        .iter()
        .map(|slot| match slot {
            None => u16::from(stack.max_stack()),
            Some(existing)
                if existing.id() == stack.id() && existing.damage() == stack.damage() =>
            {
                u16::from(existing.max_stack() - existing.count())
            }
            Some(_) => 0,
        })
        .sum();
    let moved = u16::from(stack.count()).min(capacity) as u8;
    if moved == 0 {
        return PickupResult {
            remaining: Some(stack),
            removed: false,
        };
    }
    let mut incoming =
        Some(ItemStack::new(stack.id(), moved, stack.damage()).expect("existing stack is valid"));
    let inserted = inventory
        .insert(&mut incoming)
        .expect("existing stack is valid");
    debug_assert!(inserted && incoming.is_none());
    let left = stack.count() - moved;
    PickupResult {
        remaining: (left != 0).then(|| {
            ItemStack::new(stack.id(), left, stack.damage()).expect("remaining stack is valid")
        }),
        removed: left == 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::MAIN_SLOT_COUNT;

    fn read_slot(text: &str) -> Option<(u16, u8)> {
        if text == "-" {
            return None;
        }
        let (id, count) = text.split_once(':').unwrap();
        Some((id.parse().unwrap(), count.parse().unwrap()))
    }

    #[test]
    fn entity_collision_matches_native_matrix() {
        for line in include_str!("../../../tests/fixtures/item_pickup/native.tsv")
            .lines()
            .skip(1)
        {
            let fields: Vec<_> = line.split('\t').collect();
            assert_eq!(fields.len(), 9, "{line}");
            let id: u16 = fields[0].parse().unwrap();
            let count: u8 = fields[1].parse().unwrap();
            let delay: i32 = fields[2].parse().unwrap();
            let slot0: u8 = fields[3].parse().unwrap();
            let mut inventory = Inventory::new();
            for slot in 0..MAIN_SLOT_COUNT {
                inventory
                    .set_slot(slot, Some(ItemStack::new(3, 64, 0).unwrap()))
                    .unwrap();
            }
            inventory
                .set_slot(
                    0,
                    (slot0 != 0).then(|| ItemStack::new(id, slot0, 0).unwrap()),
                )
                .unwrap();
            if fields[4] == "true" {
                inventory.set_slot(1, None).unwrap();
            }
            let result = collide(
                &mut inventory,
                ItemStack::new(id, count, 0).unwrap(),
                delay,
                false,
            );
            for (index, expected) in [(0, fields[5]), (1, fields[6])] {
                assert_eq!(
                    inventory
                        .stack_at(index)
                        .unwrap()
                        .map(|s| (s.id(), s.count())),
                    read_slot(expected),
                    "{line}"
                );
            }
            assert_eq!(
                result.remaining.map_or(0, ItemStack::count),
                fields[7].parse::<u8>().unwrap(),
                "{line}"
            );
            assert_eq!(result.removed, fields[8].parse::<bool>().unwrap(), "{line}");
        }
    }

    #[test]
    fn client_does_not_pick_up() {
        let mut inv = Inventory::new();
        let stack = ItemStack::new(1, 1, 0).unwrap();
        assert_eq!(
            collide(&mut inv, stack, 0, true),
            PickupResult {
                remaining: Some(stack),
                removed: false
            }
        );
        assert_eq!(inv.stack_at(0).unwrap(), None);
    }
}
