//! State and hit testing for the native 3×3 crafting-table screen.
//!
//! The slot coordinates are taken from the pinned client `it` container
//! constructor (screen `oo`): 3×3 input slots, a result slot, and the native
//! player inventory positions.

use beta_core::items::{Inventory, ItemStack};

use crate::hud::Rect;

pub const PANEL_WIDTH: f32 = 176.0;
pub const PANEL_HEIGHT: f32 = 166.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CraftingTableLayout {
    pub panel: Rect,
    pub grid: [Rect; 9],
    pub result: Rect,
    pub main_inventory: [Rect; 36],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CraftingTableHit {
    Grid(usize),
    Result,
}

/// Native workbench panel and all slot hitboxes in physical viewport pixels.
pub fn native_layout(width: u32, height: u32, scale: u32) -> CraftingTableLayout {
    let scale = scale.max(1);
    let logical_width = width.div_ceil(scale);
    let logical_height = height.div_ceil(scale);
    let s = scale as f32;
    let origin_x = (logical_width as i32 / 2 - 88) as f32 * s;
    let origin_y = (logical_height as i32 / 2 - 83) as f32 * s;
    let panel = Rect {
        x: origin_x,
        y: origin_y,
        width: PANEL_WIDTH * s,
        height: PANEL_HEIGHT * s,
    };
    let at = |x: f32, y: f32| Rect {
        x: origin_x + x * s,
        y: origin_y + y * s,
        width: 16.0 * s,
        height: 16.0 * s,
    };
    CraftingTableLayout {
        panel,
        grid: std::array::from_fn(|slot| {
            at(30.0 + (slot % 3 * 18) as f32, 17.0 + (slot / 3 * 18) as f32)
        }),
        result: at(124.0, 35.0),
        main_inventory: std::array::from_fn(|slot| {
            let y = if slot < 9 {
                142.0
            } else {
                84.0 + ((slot - 9) / 9 * 18) as f32
            };
            at((8 + slot % 9 * 18) as f32, y)
        }),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CraftingTableScreen {
    open: bool,
    cursor: Option<ItemStack>,
    grid: [Option<ItemStack>; 9],
}

impl Default for CraftingTableScreen {
    fn default() -> Self {
        Self::new()
    }
}

impl CraftingTableScreen {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            open: false,
            cursor: None,
            grid: [None; 9],
        }
    }

    /// Open the screen without changing its retained grid or cursor state.
    pub fn open(&mut self) {
        self.open = true;
    }

    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    #[must_use]
    pub const fn cursor_stack(&self) -> Option<ItemStack> {
        self.cursor
    }

    #[must_use]
    pub const fn grid_stacks(&self) -> [Option<ItemStack>; 9] {
        self.grid
    }

    #[must_use]
    pub fn result_stack(&self) -> Option<ItemStack> {
        let stacks = self.grid.map(|stack| {
            stack.map(|stack| beta_core::basic_crafting::Stack {
                id: stack.id(),
                count: stack.count(),
                damage: stack.damage(),
            })
        });
        // Full-registry lookup; every frozen native result is supported by the
        // item registry, so previously silent unsupported outputs now appear.
        let output = beta_core::crafting::result_3x3(stacks)?;
        ItemStack::new(output.id, output.count, output.damage).ok()
    }

    #[must_use]
    pub fn slot_at(
        &self,
        width: u32,
        height: u32,
        scale: u32,
        x: f32,
        y: f32,
    ) -> Option<CraftingTableHit> {
        if !self.open {
            return None;
        }
        let layout = native_layout(width, height, scale);
        layout
            .grid
            .iter()
            .position(|rect| contains(*rect, x, y))
            .map(CraftingTableHit::Grid)
            .or_else(|| contains(layout.result, x, y).then_some(CraftingTableHit::Result))
    }

    /// Interact with one crafting input or output slot using native left/right
    /// pickup semantics for inputs. A result click grants one complete recipe
    /// output and consumes one item from each occupied ingredient stack.
    pub fn click_slot(&mut self, hit: CraftingTableHit, right: bool) -> bool {
        if !self.open {
            return false;
        }
        match hit {
            CraftingTableHit::Grid(slot) if slot < self.grid.len() => {
                click_stack(&mut self.cursor, &mut self.grid[slot], right)
            }
            CraftingTableHit::Grid(_) => false,
            CraftingTableHit::Result => self.take_result(),
        }
    }

    /// Interact with one of the 36 main inventory slots.
    pub fn click_main(&mut self, inventory: &mut Inventory, slot: usize, right: bool) -> bool {
        if !self.open || slot >= 36 {
            return false;
        }
        let Ok(target) = inventory.stack_at(slot) else {
            return false;
        };
        if right {
            if self.cursor.is_none() {
                let Some(stack) = target else { return false };
                let amount = stack.count().div_ceil(2);
                self.cursor = inventory.split_slot(slot, amount).ok();
                return self.cursor.is_some();
            }
            let mut held = self.cursor.take().unwrap();
            match target {
                None => {
                    let _ = inventory.set_slot(slot, held.split(1).ok());
                }
                Some(target) if same_kind(target, held) && target.count() < target.max_stack() => {
                    let _ = held.split(1);
                    let _ = inventory.set_slot(
                        slot,
                        ItemStack::new(target.id(), target.count() + 1, target.damage()).ok(),
                    );
                }
                Some(_) => {}
            }
            if held.count() > 0 {
                self.cursor = Some(held);
            }
            return true;
        }

        let held = self.cursor.take();
        match (held, target) {
            (None, Some(_)) => self.cursor = inventory.set_slot(slot, None).ok().flatten(),
            (Some(held), None) => {
                let _ = inventory.set_slot(slot, Some(held));
            }
            (Some(mut held), Some(target)) if same_kind(held, target) => {
                let moved = held
                    .max_stack()
                    .saturating_sub(target.count())
                    .min(held.count());
                if moved > 0 {
                    let _ = held.split(moved);
                    let _ = inventory.set_slot(
                        slot,
                        ItemStack::new(target.id(), target.count() + moved, target.damage()).ok(),
                    );
                }
                if held.count() > 0 {
                    self.cursor = Some(held);
                }
            }
            (Some(held), Some(target)) if held.count() <= target.max_stack() => {
                let _ = inventory.set_slot(slot, Some(held));
                self.cursor = Some(target);
            }
            (held, _) => self.cursor = held,
        }
        true
    }

    /// Return grid contents and cursor atomically. On insufficient capacity,
    /// inventory and screen state are preserved and the screen stays open.
    pub fn return_cursor(&mut self, inventory: &mut Inventory) -> bool {
        let mut staged = inventory.clone();
        for stack in self.grid.into_iter().chain([self.cursor]).flatten() {
            let mut incoming = Some(stack);
            if !matches!(staged.insert(&mut incoming), Ok(true)) {
                return false;
            }
        }
        *inventory = staged;
        self.grid = [None; 9];
        self.cursor = None;
        true
    }

    /// Close only after every carried item has been returned safely.
    pub fn close(&mut self, inventory: &mut Inventory) -> bool {
        if !self.open || !self.return_cursor(inventory) {
            return false;
        }
        self.open = false;
        true
    }

    fn take_result(&mut self) -> bool {
        let Some(output) = self.result_stack() else {
            return false;
        };
        let Some(mut cursor) = self.cursor else {
            self.cursor = Some(output);
            self.consume_recipe();
            return true;
        };
        if !same_kind(cursor, output)
            || cursor.count().saturating_add(output.count()) > cursor.max_stack()
        {
            return false;
        }
        cursor = match ItemStack::new(
            cursor.id(),
            cursor.count() + output.count(),
            cursor.damage(),
        ) {
            Ok(stack) => stack,
            Err(_) => return false,
        };
        self.cursor = Some(cursor);
        self.consume_recipe();
        true
    }

    fn consume_recipe(&mut self) {
        for ingredient in &mut self.grid {
            if let Some(stack) = ingredient.as_mut() {
                let _ = stack.split(1);
                if stack.count() == 0 {
                    *ingredient = None;
                }
            }
        }
    }
}

fn contains(rect: Rect, x: f32, y: f32) -> bool {
    x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height
}

fn same_kind(left: ItemStack, right: ItemStack) -> bool {
    left.id() == right.id() && left.damage() == right.damage()
}

fn click_stack(
    cursor: &mut Option<ItemStack>,
    target: &mut Option<ItemStack>,
    right: bool,
) -> bool {
    if right {
        if cursor.is_none() {
            let Some(mut held) = *target else {
                return false;
            };
            let amount = held.count().div_ceil(2);
            *cursor = held.split(amount).ok();
            *target = (held.count() > 0).then_some(held);
            return cursor.is_some();
        }
        let mut held = cursor.take().unwrap();
        match *target {
            None => *target = held.split(1).ok(),
            Some(existing)
                if same_kind(existing, held) && existing.count() < existing.max_stack() =>
            {
                let _ = held.split(1);
                *target =
                    ItemStack::new(existing.id(), existing.count() + 1, existing.damage()).ok();
            }
            Some(_) => {}
        }
        if held.count() > 0 {
            *cursor = Some(held);
        }
        return true;
    }

    match (cursor.take(), *target) {
        (None, Some(stack)) => {
            *target = None;
            *cursor = Some(stack);
        }
        (Some(stack), None) => *target = Some(stack),
        (Some(mut held), Some(existing)) if same_kind(held, existing) => {
            let moved = held
                .max_stack()
                .saturating_sub(existing.count())
                .min(held.count());
            if moved > 0 {
                let _ = held.split(moved);
                *target =
                    ItemStack::new(existing.id(), existing.count() + moved, existing.damage()).ok();
            }
            if held.count() > 0 {
                *cursor = Some(held);
            }
        }
        (Some(held), Some(existing)) if held.count() <= existing.max_stack() => {
            *target = Some(held);
            *cursor = Some(existing);
        }
        (held, _) => *cursor = held,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(id: u16, count: u8) -> ItemStack {
        ItemStack::new(id, count, 0).unwrap()
    }

    #[test]
    fn native_workbench_hitboxes_match_client_constructor_coordinates() {
        let layout = native_layout(854, 480, 1);
        assert_eq!(
            layout.panel,
            Rect {
                x: 339.0,
                y: 157.0,
                width: 176.0,
                height: 166.0
            }
        );
        assert_eq!(
            layout.grid[0],
            Rect {
                x: 369.0,
                y: 174.0,
                width: 16.0,
                height: 16.0
            }
        );
        assert_eq!(
            layout.grid[8],
            Rect {
                x: 405.0,
                y: 210.0,
                width: 16.0,
                height: 16.0
            }
        );
        assert_eq!(
            layout.result,
            Rect {
                x: 463.0,
                y: 192.0,
                width: 16.0,
                height: 16.0
            }
        );
        assert_eq!(layout.main_inventory[9].y, 241.0);
        assert_eq!(layout.main_inventory[0].y, 299.0);
        let mut screen = CraftingTableScreen::new();
        screen.open();
        assert_eq!(
            screen.slot_at(854, 480, 1, 369.0, 174.0),
            Some(CraftingTableHit::Grid(0))
        );
        assert_eq!(
            screen.slot_at(854, 480, 1, 463.0, 192.0),
            Some(CraftingTableHit::Result)
        );
        assert_eq!(screen.slot_at(854, 480, 1, 385.0, 174.0), None);
    }

    #[test]
    fn grid_and_inventory_clicks_share_cursor_and_result_consumes_one_recipe() {
        let mut screen = CraftingTableScreen::new();
        screen.open();
        let mut inventory = Inventory::new();
        inventory.set_slot(0, Some(stack(5, 4))).unwrap();
        assert!(screen.click_main(&mut inventory, 0, false));
        assert_eq!(screen.cursor_stack(), Some(stack(5, 4)));
        assert!(screen.click_slot(CraftingTableHit::Grid(0), true));
        assert_eq!(screen.cursor_stack(), Some(stack(5, 3)));
        assert_eq!(screen.grid_stacks()[0], Some(stack(5, 1)));
        assert!(screen.click_slot(CraftingTableHit::Grid(1), true));
        assert_eq!(screen.cursor_stack(), Some(stack(5, 2)));
        assert!(screen.click_slot(CraftingTableHit::Grid(3), true));
        assert_eq!(screen.cursor_stack(), Some(stack(5, 1)));
        assert!(screen.click_slot(CraftingTableHit::Grid(4), true));
        assert_eq!(screen.cursor_stack(), None);
        assert_eq!(screen.result_stack(), Some(stack(58, 1)));
        assert!(screen.click_slot(CraftingTableHit::Result, false));
        assert_eq!(screen.cursor_stack(), Some(stack(58, 1)));
        assert!(screen.grid_stacks().iter().all(Option::is_none));
        assert!(screen.click_main(&mut inventory, 1, false));
        assert_eq!(inventory.stack_at(1).unwrap(), Some(stack(58, 1)));
    }

    #[test]
    fn dye_mixing_works_in_opposite_table_corners() {
        let mut screen = CraftingTableScreen::new();
        screen.open();
        let mut inventory = Inventory::new();
        inventory
            .set_slot(0, Some(ItemStack::new(351, 1, 1).unwrap()))
            .unwrap();
        inventory
            .set_slot(1, Some(ItemStack::new(351, 1, 15).unwrap()))
            .unwrap();
        assert!(screen.click_main(&mut inventory, 0, false));
        assert!(screen.click_slot(CraftingTableHit::Grid(0), false));
        assert!(screen.click_main(&mut inventory, 1, false));
        assert!(screen.click_slot(CraftingTableHit::Grid(8), false));
        assert_eq!(
            screen.result_stack(),
            Some(ItemStack::new(351, 2, 9).unwrap())
        );
        assert!(screen.click_slot(CraftingTableHit::Result, false));
        assert_eq!(
            screen.cursor_stack(),
            Some(ItemStack::new(351, 2, 9).unwrap())
        );
        assert!(screen.grid_stacks().iter().all(Option::is_none));
    }

    #[test]
    fn crafting_wooden_pickaxe_consumes_materials_and_returns_tool() {
        let mut screen = CraftingTableScreen::new();
        screen.open();
        let mut inventory = Inventory::new();
        inventory.set_slot(0, Some(stack(5, 3))).unwrap();
        inventory.set_slot(1, Some(stack(280, 2))).unwrap();
        assert!(screen.click_main(&mut inventory, 0, false));
        for slot in [0, 1, 2] {
            assert!(screen.click_slot(CraftingTableHit::Grid(slot), true));
        }
        assert!(screen.click_main(&mut inventory, 1, false));
        for slot in [4, 7] {
            assert!(screen.click_slot(CraftingTableHit::Grid(slot), true));
        }
        assert_eq!(screen.result_stack(), Some(stack(270, 1)));
        assert!(screen.click_slot(CraftingTableHit::Result, false));
        assert_eq!(screen.cursor_stack(), Some(stack(270, 1)));
        assert!(screen.grid_stacks().iter().all(Option::is_none));
        assert!(screen.click_main(&mut inventory, 0, false));
        assert_eq!(inventory.stack_at(0).unwrap(), Some(stack(270, 1)));
    }

    #[test]
    fn iron_pickaxe_recipe_works_through_workbench_slots() {
        let mut screen = CraftingTableScreen::new();
        screen.open();
        let mut inventory = Inventory::new();
        inventory.set_slot(0, Some(stack(265, 3))).unwrap();
        inventory.set_slot(1, Some(stack(280, 2))).unwrap();
        assert!(screen.click_main(&mut inventory, 0, false));
        for slot in [0, 1, 2] {
            assert!(screen.click_slot(CraftingTableHit::Grid(slot), true));
        }
        assert!(screen.click_main(&mut inventory, 1, false));
        for slot in [4, 7] {
            assert!(screen.click_slot(CraftingTableHit::Grid(slot), true));
        }
        assert_eq!(screen.result_stack(), Some(stack(257, 1)));
        assert!(screen.click_slot(CraftingTableHit::Result, false));
        assert_eq!(screen.cursor_stack(), Some(stack(257, 1)));
        assert!(screen.grid_stacks().iter().all(Option::is_none));
    }

    #[test]
    fn iron_chestplate_can_be_crafted_through_workbench() {
        let mut screen = CraftingTableScreen::new();
        screen.open();
        let mut inventory = Inventory::new();
        inventory.set_slot(0, Some(stack(265, 8))).unwrap();
        assert!(screen.click_main(&mut inventory, 0, false));
        for slot in [0, 2, 3, 4, 5, 6, 7, 8] {
            assert!(screen.click_slot(CraftingTableHit::Grid(slot), true));
        }
        assert_eq!(screen.result_stack(), Some(stack(307, 1)));
        assert!(screen.click_slot(CraftingTableHit::Result, false));
        assert_eq!(screen.cursor_stack(), Some(stack(307, 1)));
        assert!(screen.grid_stacks().iter().all(Option::is_none));
    }

    #[test]
    fn iron_ingots_form_a_placeable_block_through_workbench() {
        let mut screen = CraftingTableScreen::new();
        screen.open();
        let mut inventory = Inventory::new();
        inventory.set_slot(0, Some(stack(265, 9))).unwrap();
        assert!(screen.click_main(&mut inventory, 0, false));
        for slot in 0..9 {
            assert!(screen.click_slot(CraftingTableHit::Grid(slot), true));
        }
        assert_eq!(screen.result_stack(), Some(stack(42, 1)));
        assert!(screen.click_slot(CraftingTableHit::Result, false));
        assert_eq!(screen.cursor_stack(), Some(stack(42, 1)));
        assert!(screen.grid_stacks().iter().all(Option::is_none));
    }

    #[test]
    fn lapis_dye_forms_a_block_through_workbench() {
        let mut screen = CraftingTableScreen::new();
        screen.open();
        let mut inventory = Inventory::new();
        inventory
            .set_slot(0, Some(ItemStack::new(351, 9, 4).unwrap()))
            .unwrap();
        assert!(screen.click_main(&mut inventory, 0, false));
        for slot in 0..9 {
            assert!(screen.click_slot(CraftingTableHit::Grid(slot), true));
        }
        assert_eq!(screen.result_stack(), Some(stack(22, 1)));
        assert!(screen.click_slot(CraftingTableHit::Result, false));
        assert_eq!(screen.cursor_stack(), Some(stack(22, 1)));
        assert!(screen.grid_stacks().iter().all(Option::is_none));
    }

    #[test]
    fn books_and_planks_form_a_bookshelf_through_workbench() {
        let mut screen = CraftingTableScreen::new();
        screen.open();
        let mut inventory = Inventory::new();
        inventory.set_slot(0, Some(stack(5, 6))).unwrap();
        inventory.set_slot(1, Some(stack(340, 3))).unwrap();
        assert!(screen.click_main(&mut inventory, 0, false));
        for slot in [0, 1, 2, 6, 7, 8] {
            assert!(screen.click_slot(CraftingTableHit::Grid(slot), true));
        }
        assert!(screen.click_main(&mut inventory, 1, false));
        for slot in [3, 4, 5] {
            assert!(screen.click_slot(CraftingTableHit::Grid(slot), true));
        }
        assert_eq!(screen.result_stack(), Some(stack(47, 1)));
        assert!(screen.click_slot(CraftingTableHit::Result, false));
        assert_eq!(screen.cursor_stack(), Some(stack(47, 1)));
        assert!(screen.grid_stacks().iter().all(Option::is_none));
    }

    #[test]
    fn chest_and_furnace_results_render_as_native_cube_icons() {
        use crate::inventory_screen::stack_vertices;
        for (material, output) in [(5, 54), (4, 61)] {
            let mut screen = CraftingTableScreen::new();
            screen.open();
            let mut inventory = Inventory::new();
            inventory.set_slot(0, Some(stack(material, 8))).unwrap();
            assert!(screen.click_main(&mut inventory, 0, false));
            for slot in [0, 1, 2, 3, 5, 6, 7, 8] {
                assert!(screen.click_slot(CraftingTableHit::Grid(slot), true));
            }
            let result = screen.result_stack().unwrap();
            assert_eq!(result, stack(output, 1));
            let (cubes, terrain, items, _) = stack_vertices(
                [(
                    Rect {
                        x: 10.0,
                        y: 20.0,
                        width: 16.0,
                        height: 16.0,
                    },
                    result,
                )],
                320,
                240,
                1,
            );
            assert_eq!(cubes.len(), 36, "output ID {output}");
            assert!(terrain.is_empty());
            assert!(items.is_empty());
            assert!(screen.click_slot(CraftingTableHit::Result, false));
            assert_eq!(screen.cursor_stack(), Some(result));
            assert!(screen.grid_stacks().iter().all(Option::is_none));
        }
    }

    #[test]
    fn close_returns_everything_or_preserves_screen_and_inventory() {
        let mut screen = CraftingTableScreen::new();
        screen.open();
        let mut inventory = Inventory::new();
        for slot in 0..36 {
            inventory.set_slot(slot, Some(stack(1, 64))).unwrap();
        }
        screen.grid[0] = Some(stack(5, 2));
        screen.cursor = Some(stack(280, 1));
        let before = inventory.clone();
        assert!(!screen.close(&mut inventory));
        assert_eq!(inventory, before);
        assert!(screen.is_open());
        assert_eq!(screen.grid[0], Some(stack(5, 2)));
        assert_eq!(screen.cursor, Some(stack(280, 1)));

        let mut inventory = Inventory::new();
        assert!(screen.close(&mut inventory));
        assert!(!screen.is_open());
        assert_eq!(inventory.stack_at(0).unwrap(), Some(stack(5, 2)));
        assert_eq!(inventory.stack_at(1).unwrap(), Some(stack(280, 1)));
        assert!(screen.grid_stacks().iter().all(Option::is_none));
        assert_eq!(screen.cursor_stack(), None);
    }

    #[test]
    fn metadata_slab_result_is_constructible_and_click_consumes_one_recipe() {
        let mut screen = CraftingTableScreen::new();
        screen.open();
        for slot in [0, 1, 2] {
            screen.grid[slot] = Some(stack(4, 1));
        }
        // Native result 44:3:3 is a constructible ItemStack after the limits
        // extension; the old table hardcoded only a subset of result IDs.
        assert_eq!(
            screen.result_stack(),
            Some(ItemStack::new(44, 3, 3).unwrap())
        );
        assert!(screen.click_slot(CraftingTableHit::Result, false));
        assert_eq!(
            screen.cursor_stack(),
            Some(ItemStack::new(44, 3, 3).unwrap())
        );
        assert!(screen.grid.iter().all(Option::is_none));
        let mut inventory = Inventory::new();
        assert!(screen.return_cursor(&mut inventory));
        assert_eq!(
            inventory.stack_at(0).unwrap(),
            Some(ItemStack::new(44, 3, 3).unwrap())
        );
    }
}
