//! Runtime for an in-memory collection of dropped item entities.
//!
//! The caller owns block harvesting, physics queries, rendering and world
//! persistence. In particular, items must not be made invisible by integrating
//! pickup without also rendering them.
use crate::{
    geometry::Aabb,
    item_pickup,
    item_tick::ItemSpawn,
    items::{Inventory, ItemStack},
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DroppedItem {
    pub stack: ItemStack,
    pub entity: ItemSpawn,
}

impl DroppedItem {
    #[must_use]
    pub fn spawn(
        stack: ItemStack,
        position: [f64; 3],
        random: [f64; 4],
        pickup_delay: i32,
    ) -> Self {
        let mut entity = ItemSpawn::new(position, random);
        entity.tick.pickup_delay = pickup_delay;
        Self { stack, entity }
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct ItemEntities {
    items: Vec<DroppedItem>,
}

impl ItemEntities {
    pub fn spawn(&mut self, item: DroppedItem) {
        self.items.push(item);
    }

    #[must_use]
    pub fn items(&self) -> &[DroppedItem] {
        &self.items
    }

    /// Tick one entity in the world's entity-list order. Returns false when
    /// the entity has expired and was removed (later indices then shift).
    pub fn tick_one(&mut self, index: usize, boxes: &[Aabb], slipperiness: Option<f32>) -> bool {
        let item = &mut self.items[index];
        item.entity.dry_tick(boxes, slipperiness);
        if item.entity.tick.removed {
            self.items.remove(index);
            false
        } else {
            true
        }
    }

    /// Dispatch player collisions when the player's own entity tick runs.
    /// Beta expands the player's box by one block horizontally, not vertically.
    pub fn pickup(&mut self, inventory: &mut Inventory, player_box: Aabb, player_alive: bool) {
        if !player_alive {
            return;
        }
        let query = player_box.expanded(1.0, 0.0, 1.0);
        for item in &mut self.items {
            if !query.intersects(item.entity.motion.bbox) {
                continue;
            }
            let result =
                item_pickup::collide(inventory, item.stack, item.entity.tick.pickup_delay, false);
            if let Some(remaining) = result.remaining {
                item.stack = remaining;
            }
            if result.removed {
                item.entity.tick.removed = true;
            }
        }
        self.items.retain(|item| !item.entity.tick.removed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::MAIN_SLOT_COUNT;
    fn stack(id: u16, count: u8) -> ItemStack {
        ItemStack::new(id, count, 0).unwrap()
    }
    fn player_box() -> Aabb {
        Aabb::new([-0.3, 9.0, -0.3], [0.3, 11.0, 0.3])
    }

    #[test]
    fn delay_then_pickup_updates_inventory_and_removes_entity() {
        let mut items = ItemEntities::default();
        let mut inv = Inventory::new();
        items.spawn(DroppedItem::spawn(
            stack(4, 3),
            [0.0, 10.0, 0.0],
            [0.5; 4],
            2,
        ));
        items.tick_one(0, &[], None);
        items.pickup(&mut inv, player_box(), true);
        assert_eq!(items.items()[0].entity.tick.pickup_delay, 1);
        assert_eq!(inv.stack_at(0).unwrap(), None);
        items.tick_one(0, &[], None);
        items.pickup(&mut inv, player_box(), true);
        assert!(items.items().is_empty());
        assert_eq!(inv.stack_at(0).unwrap(), Some(stack(4, 3)));
    }

    #[test]
    fn full_inventory_retains_partial_entity_stack() {
        let mut items = ItemEntities::default();
        let mut inv = Inventory::new();
        for i in 0..MAIN_SLOT_COUNT {
            inv.set_slot(i, Some(stack(3, 64))).unwrap();
        }
        inv.set_slot(0, Some(stack(4, 63))).unwrap();
        items.spawn(DroppedItem::spawn(
            stack(4, 4),
            [0.0, 10.0, 0.0],
            [0.5; 4],
            0,
        ));
        items.tick_one(0, &[], None);
        items.pickup(&mut inv, player_box(), true);
        assert_eq!(inv.stack_at(0).unwrap(), Some(stack(4, 64)));
        assert_eq!(items.items()[0].stack, stack(4, 3));
    }

    #[test]
    fn pickup_order_and_expanded_player_bounds() {
        let mut inv = Inventory::new();
        let mut items = ItemEntities::default();
        items.spawn(DroppedItem::spawn(
            stack(4, 1),
            [1.0, 10.0, 0.0],
            [0.5; 4],
            1,
        ));
        items.pickup(&mut inv, player_box(), true);
        assert_eq!(items.items().len(), 1);
        items.tick_one(0, &[], None);
        items.pickup(&mut inv, player_box(), false);
        assert_eq!(items.items().len(), 1);
        items.pickup(&mut inv, player_box(), true);
        assert!(items.items().is_empty());
        assert_eq!(inv.stack_at(0).unwrap(), Some(stack(4, 1)));
    }

    #[test]
    fn aged_item_despawns_before_pickup() {
        let mut items = ItemEntities::default();
        let mut inv = Inventory::new();
        let mut item = DroppedItem::spawn(stack(4, 1), [0.0, 10.0, 0.0], [0.5; 4], 0);
        item.entity.tick.age = 5999;
        items.spawn(item);
        items.tick_one(0, &[], None);
        items.pickup(&mut inv, player_box(), true);
        assert!(items.items().is_empty());
        assert_eq!(inv.stack_at(0).unwrap(), None);
    }
}

/// Spawn one block-drop item using the original block helper's world-RNG
/// offsets. The separate random draws are supplied for the entity constructor,
/// which uses `Math.random()` rather than this world RNG.
#[must_use]
pub fn spawn_block_drop(
    stack: ItemStack,
    block: [i32; 3],
    world_random: &mut crate::java_random::JavaRandom,
    entity_random: [f64; 4],
) -> DroppedItem {
    let position = std::array::from_fn(|axis| {
        let random_offset = f64::from(world_random.next_float() * 0.7_f32);
        let padding = f64::from(1.0_f32 - 0.7_f32) * 0.5;
        f64::from(block[axis]) + random_offset + padding
    });
    DroppedItem::spawn(stack, position, entity_random, 10)
}

#[cfg(test)]
mod block_spawn_tests {
    use super::*;
    use crate::java_random::JavaRandom;

    #[test]
    fn drop_spawn_matches_native_position_delay_and_rng_consumption() {
        for row in include_str!("../../../tests/fixtures/block_drop_spawn/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<_> = row.split('\t').collect();
            let mut random = JavaRandom::new(f[0].parse().unwrap());
            let block = [
                f[1].parse().unwrap(),
                f[2].parse().unwrap(),
                f[3].parse().unwrap(),
            ];
            let stack = ItemStack::new(
                f[8].parse().unwrap(),
                f[9].parse().unwrap(),
                f[10].parse().unwrap(),
            )
            .unwrap();
            let drop = spawn_block_drop(stack, block, &mut random, [0.5; 4]);
            for axis in 0..3 {
                assert_eq!(
                    drop.entity.motion.position[axis].to_bits(),
                    u64::from_str_radix(f[4 + axis], 16).unwrap(),
                    "{row}"
                );
            }
            assert_eq!(
                drop.entity.tick.pickup_delay,
                f[7].parse().unwrap(),
                "{row}"
            );
            assert_eq!(random.next_int(), f[11].parse().unwrap(), "{row}");
        }
    }
}
