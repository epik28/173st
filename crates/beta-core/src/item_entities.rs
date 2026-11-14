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

    /// Advance one dry-world tick. The collision query returns nearby boxes and
    /// the surface slipperiness for this entity; the pickup query decides if the
    /// player collision dispatch should run, without imposing a hitbox guess.
    pub fn tick(
        &mut self,
        inventory: &mut Inventory,
        mut collision: impl FnMut(&DroppedItem) -> (Vec<Aabb>, Option<f32>),
        mut player_touches: impl FnMut(&DroppedItem) -> bool,
    ) {
        for item in &mut self.items {
            let (boxes, slipperiness) = collision(item);
            item.entity.dry_tick(&boxes, slipperiness);
            if !item.entity.tick.removed && player_touches(item) {
                let result = item_pickup::collide(
                    inventory,
                    item.stack,
                    item.entity.tick.pickup_delay,
                    false,
                );
                if let Some(remaining) = result.remaining {
                    item.stack = remaining;
                }
                if result.removed {
                    item.entity.tick.removed = true;
                }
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
    fn no_blocks(_: &DroppedItem) -> (Vec<Aabb>, Option<f32>) {
        (Vec::new(), None)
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
        items.tick(&mut inv, no_blocks, |_| true);
        assert_eq!(items.items()[0].entity.tick.pickup_delay, 1);
        assert_eq!(inv.stack_at(0).unwrap(), None);
        items.tick(&mut inv, no_blocks, |_| true);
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
        items.tick(&mut inv, no_blocks, |_| true);
        assert_eq!(inv.stack_at(0).unwrap(), Some(stack(4, 64)));
        assert_eq!(items.items()[0].stack, stack(4, 3));
    }

    #[test]
    fn aged_item_despawns_before_pickup() {
        let mut items = ItemEntities::default();
        let mut inv = Inventory::new();
        let mut item = DroppedItem::spawn(stack(4, 1), [0.0, 10.0, 0.0], [0.5; 4], 0);
        item.entity.tick.age = 5999;
        items.spawn(item);
        items.tick(&mut inv, no_blocks, |_| true);
        assert!(items.items().is_empty());
        assert_eq!(inv.stack_at(0).unwrap(), None);
    }
}
