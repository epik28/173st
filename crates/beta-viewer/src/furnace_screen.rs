//! Native furnace container/GUI state for the viewer (`bm`/`ov`).
//!
//! Slot coordinates come from the pinned client `ContainerFurnace` constructor:
//! input at (56,17), fuel at (56,53), output at (116,35), the 3×9 player main
//! inventory at (8+column*18, 84+row*18) and the hotbar row at
//! (8+column*18, 142), all inside the centered 176×166 panel. The panel and the
//! flame/progress indicators follow `GuiFurnace.drawGuiContainerBackgroundLayer`
//! and sample `/gui/furnace.png` from the pinned JAR.
//!
//! The screen is a bounded in-memory view: three furnace slots, one cursor and
//! the 36 player slots. It never writes a save; furnace contents stay in the
//! disposable `beta_viewer::furnace_runtime::FurnaceRuntime` when the screen
//! closes.

use beta_core::furnace::{FURNACE_SLOT_COUNT, FurnaceStack, FurnaceState};
use beta_core::items::{Inventory, ItemStack};

use crate::hud::{Rect, quad_vertices};
use crate::inventory_screen::{self, CountVertices};

pub const PANEL_WIDTH: f32 = 176.0;
pub const PANEL_HEIGHT: f32 = 166.0;
/// Native furnace container slots: input, fuel, output.
pub const FURNACE_CONTAINER_SLOTS: usize = FURNACE_SLOT_COUNT;
/// Player inventory slots shown by the furnace container.
pub const PLAYER_SLOT_COUNT: usize = inventory_screen::MAIN_SLOT_COUNT;

/// Native furnace panel, container slots and player slots in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FurnaceLayout {
    pub panel: Rect,
    pub furnace: [Rect; FURNACE_CONTAINER_SLOTS],
    pub player: [Rect; PLAYER_SLOT_COUNT],
}

/// A furnace-screen slot under the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FurnaceHit {
    /// Input, fuel or output container slot.
    Furnace(usize),
    /// Player inventory slot in viewer order (hotbar first).
    Player(usize),
}

/// Native furnace panel and all slot hitboxes in physical viewport pixels.
pub fn native_layout(width: u32, height: u32, scale: u32) -> FurnaceLayout {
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
    FurnaceLayout {
        panel,
        furnace: [at(56.0, 17.0), at(56.0, 53.0), at(116.0, 35.0)],
        player: std::array::from_fn(|slot| {
            let column = slot % 9;
            let relative_y = if slot < 9 {
                142.0
            } else {
                84.0 + ((slot - 9) / 9 * 18) as f32
            };
            at((8 + column * 18) as f32, relative_y)
        }),
    }
}

/// Screen transition requested by an Escape press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    Unchanged,
    Closed,
    ReleasedCapture,
}

/// Bounded furnace screen: open position, cursor and Escape handling.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FurnaceScreen {
    open: bool,
    position: Option<[i32; 3]>,
    cursor: Option<ItemStack>,
}

impl FurnaceScreen {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Open the screen for one furnace position without touching the cursor.
    pub fn open_at(&mut self, position: [i32; 3]) {
        self.open = true;
        self.position = Some(position);
    }

    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    /// Position of the furnace this screen belongs to while open.
    #[must_use]
    pub const fn position(&self) -> Option<[i32; 3]> {
        if self.open { self.position } else { None }
    }

    #[must_use]
    pub const fn cursor_stack(&self) -> Option<ItemStack> {
        self.cursor
    }

    /// Return the carried stack to the player inventory atomically. On
    /// insufficient capacity the inventory, cursor and screen are unchanged.
    pub fn return_cursor(&mut self, inventory: &mut Inventory) -> bool {
        let Some(cursor) = self.cursor else {
            return true;
        };
        let mut staged = inventory.clone();
        let mut incoming = Some(cursor);
        if !matches!(staged.insert(&mut incoming), Ok(true)) {
            return false;
        }
        *inventory = staged;
        self.cursor = None;
        true
    }

    /// Close only after the cursor was returned safely.
    pub fn close(&mut self, inventory: &mut Inventory) -> bool {
        if !self.open || !self.return_cursor(inventory) {
            return false;
        }
        self.open = false;
        self.position = None;
        true
    }

    /// Apply a physical Escape press. Closing is atomic: a failed cursor return
    /// leaves the screen open and reports no transition.
    pub fn escape(
        &mut self,
        inventory: &mut Inventory,
        pressed: bool,
        repeat: bool,
        focused: bool,
    ) -> Transition {
        if !focused || !pressed || repeat {
            return Transition::Unchanged;
        }
        if self.open {
            if self.close(inventory) {
                Transition::Closed
            } else {
                Transition::Unchanged
            }
        } else {
            Transition::ReleasedCapture
        }
    }

    /// Close on focus loss; returns whether the screen was open before.
    pub fn focus_lost(&mut self, inventory: &mut Inventory) -> bool {
        if !self.open {
            return false;
        }
        let _ = self.close(inventory);
        true
    }

    /// Slot under the pointer with the native ±1 GUI-pixel hit margin.
    #[must_use]
    pub fn hit_at(
        &self,
        width: u32,
        height: u32,
        scale: u32,
        x: f32,
        y: f32,
    ) -> Option<FurnaceHit> {
        if !self.open {
            return None;
        }
        let layout = native_layout(width, height, scale);
        let margin = scale.max(1) as f32;
        let contains = |rect: Rect| {
            x >= rect.x - margin
                && x < rect.x + rect.width + margin
                && y >= rect.y - margin
                && y < rect.y + rect.height + margin
        };
        layout
            .furnace
            .iter()
            .position(|rect| contains(*rect))
            .map(FurnaceHit::Furnace)
            .or_else(|| {
                layout
                    .player
                    .iter()
                    .position(|rect| contains(*rect))
                    .map(FurnaceHit::Player)
            })
    }

    /// Click one of the three furnace slots. Input and fuel use the accepted
    /// inventory pickup/place model; the output slot is take-only. A slot stack
    /// that the inventory model cannot represent is left untouched.
    pub fn click_furnace(&mut self, state: &mut FurnaceState, slot: usize, right: bool) -> bool {
        if !self.open || slot >= FURNACE_CONTAINER_SLOTS {
            return false;
        }
        let take_only = slot == 2;
        let mut target = state.slot(slot);
        if !click_furnace_stack(&mut self.cursor, &mut target, right, take_only) {
            return false;
        }
        let mut slots = *state.slots();
        slots[slot] = target;
        let Ok(next) = FurnaceState::new(
            slots,
            state.burn_time(),
            state.current_item_burn_time(),
            state.cook_time(),
        ) else {
            return false;
        };
        *state = next;
        true
    }

    /// Click one of the 36 player inventory slots.
    pub fn click_player(&mut self, inventory: &mut Inventory, slot: usize, right: bool) -> bool {
        if !self.open {
            return false;
        }
        inventory_screen::click_inventory_slot(&mut self.cursor, inventory, slot, right)
    }
}

/// Native `sk.b(int)`: cook progress scaled by `scale`.
#[must_use]
pub fn cook_progress_scaled(state: &FurnaceState, scale: i32) -> i32 {
    if scale <= 0 {
        return 0;
    }
    state.cook_time() * scale / beta_core::furnace::COOK_TICKS
}

/// Native `sk.c(int)`: remaining burn scaled by `scale`.
///
/// The native method writes 200 into `currentItemBurnTime` when it is zero; the
/// same value is computed here without mutating the accepted core state.
#[must_use]
pub fn burn_remaining_scaled(state: &FurnaceState, scale: i32) -> i32 {
    if scale <= 0 {
        return 0;
    }
    let total = if state.current_item_burn_time() == 0 {
        200
    } else {
        state.current_item_burn_time()
    };
    state.burn_time() * scale / total
}

/// Furnace panel and indicator quads, in native draw order.
pub struct FurnaceGuiVertices {
    pub panel: Vec<[f32; 4]>,
    pub indicators: Vec<[f32; 4]>,
}

/// Build the native furnace panel, flame and progress arrow. Indicator UVs
/// address the 176.. atlas column of `/gui/furnace.png`.
#[must_use]
pub fn gui_vertices(
    state: &FurnaceState,
    width: u32,
    height: u32,
    scale: u32,
) -> FurnaceGuiVertices {
    let scale = scale.max(1);
    let layout = native_layout(width, height, scale);
    let s = scale as f32;
    let viewport = (width, height);
    let panel = quad_vertices(
        layout.panel,
        Rect {
            x: 0.0,
            y: 0.0,
            width: PANEL_WIDTH,
            height: PANEL_HEIGHT,
        },
        viewport,
    )
    .to_vec();
    let mut indicators = Vec::new();
    if state.is_burning() {
        let remaining = burn_remaining_scaled(state, 12).clamp(0, 12);
        let flame_height = remaining as f32 + 2.0;
        indicators.extend(quad_vertices(
            Rect {
                x: layout.panel.x + 56.0 * s,
                y: layout.panel.y + (48 - remaining) as f32 * s,
                width: 14.0 * s,
                height: flame_height * s,
            },
            Rect {
                x: 176.0,
                y: (12 - remaining) as f32,
                width: 14.0,
                height: flame_height,
            },
            viewport,
        ));
    }
    let progress = cook_progress_scaled(state, 24).clamp(0, 24);
    let arrow_width = progress as f32 + 1.0;
    indicators.extend(quad_vertices(
        Rect {
            x: layout.panel.x + 79.0 * s,
            y: layout.panel.y + 34.0 * s,
            width: arrow_width * s,
            height: 16.0 * s,
        },
        Rect {
            x: 176.0,
            y: 14.0,
            width: arrow_width,
            height: 16.0,
        },
        viewport,
    ));
    FurnaceGuiVertices { panel, indicators }
}

/// Item icon passes for the three furnace slots and the 36 player slots.
pub struct FurnaceItemVertices {
    pub cubes: Vec<[f32; 7]>,
    pub terrain: Vec<[f32; 4]>,
    pub items: Vec<[f32; 4]>,
    pub counts: CountVertices,
    /// Furnace slots whose native stack has no supported inventory icon
    /// representation. They stay undrawn rather than being replaced.
    pub unsupported_furnace: usize,
}

/// Build icon and count vertices for the visible furnace and player slots.
#[must_use]
pub fn item_vertices(
    state: &FurnaceState,
    inventory: &Inventory,
    width: u32,
    height: u32,
    scale: u32,
) -> FurnaceItemVertices {
    let layout = native_layout(width, height, scale);
    let mut unsupported_furnace = 0;
    let mut stacks = Vec::new();
    for slot in 0..FURNACE_CONTAINER_SLOTS {
        if let Some(stack) = state.slot(slot) {
            match stack.to_item_stack() {
                Some(item) => stacks.push((layout.furnace[slot], item)),
                None => unsupported_furnace += 1,
            }
        }
    }
    for slot in 0..PLAYER_SLOT_COUNT {
        if let Ok(Some(stack)) = inventory.stack_at(slot) {
            stacks.push((layout.player[slot], stack));
        }
    }
    let (cubes, terrain, items, counts) =
        inventory_screen::stack_vertices(stacks, width, height, scale);
    FurnaceItemVertices {
        cubes,
        terrain,
        items,
        counts,
        unsupported_furnace,
    }
}

/// Cursor interaction for one furnace slot. All work happens on local copies
/// and is committed only when the resulting stack is representable.
fn click_furnace_stack(
    cursor: &mut Option<ItemStack>,
    target: &mut Option<FurnaceStack>,
    right: bool,
    take_only: bool,
) -> bool {
    let mut target_item = match *target {
        None => None,
        Some(stack) => match stack.to_item_stack() {
            Some(item) => Some(item),
            // Native-only variants (e.g. charcoal damage 1) are explicit: the
            // slot is left exactly as it is instead of inventing an icon/stack.
            None => return false,
        },
    };
    let mut held = *cursor;
    if right {
        click_right(&mut held, &mut target_item, take_only);
    } else {
        click_left(&mut held, &mut target_item, take_only);
    }
    *cursor = held;
    *target = target_item.map(FurnaceStack::from_item_stack);
    true
}

fn click_left(
    cursor: &mut Option<ItemStack>,
    target: &mut Option<ItemStack>,
    take_only: bool,
) -> bool {
    if take_only {
        return take_from_slot(cursor, target, false);
    }
    match (cursor.take(), *target) {
        (None, Some(stack)) => {
            *target = None;
            *cursor = Some(stack);
        }
        (Some(stack), None) => *target = Some(stack),
        (Some(mut held), Some(existing)) if same_kind(held, existing) => {
            let moved = existing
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

fn click_right(
    cursor: &mut Option<ItemStack>,
    target: &mut Option<ItemStack>,
    take_only: bool,
) -> bool {
    if take_only {
        return take_from_slot(cursor, target, true);
    }
    if cursor.is_none() {
        let Some(mut held) = *target else {
            return false;
        };
        let amount = held.count().div_ceil(2);
        *cursor = held.split(amount).ok();
        *target = (held.count() > 0).then_some(held);
        return true;
    }
    let mut held = cursor.take().unwrap();
    match *target {
        None => *target = held.split(1).ok(),
        Some(existing) if same_kind(existing, held) && existing.count() < existing.max_stack() => {
            let _ = held.split(1);
            *target = ItemStack::new(existing.id(), existing.count() + 1, existing.damage()).ok();
        }
        Some(_) => {}
    }
    if held.count() > 0 {
        *cursor = Some(held);
    }
    true
}

/// Move items only out of a take-only slot (the furnace output) into the
/// cursor. Nothing can ever be placed back into the slot.
fn take_from_slot(
    cursor: &mut Option<ItemStack>,
    target: &mut Option<ItemStack>,
    right: bool,
) -> bool {
    match *cursor {
        None => {
            let Some(mut slot) = *target else {
                return false;
            };
            let amount = if right {
                slot.count().div_ceil(2)
            } else {
                slot.count()
            };
            let Some(taken) = slot.split(amount).ok() else {
                return false;
            };
            *cursor = Some(taken);
            *target = (slot.count() > 0).then_some(slot);
            true
        }
        Some(mut held) => {
            let Some(mut slot) = *target else {
                return true;
            };
            if !same_kind(held, slot) {
                return true;
            }
            let amount = if right { 1 } else { held.max_stack() };
            let capacity = held.max_stack().saturating_sub(held.count());
            let moved = capacity.min(amount).min(slot.count());
            if moved > 0 {
                let _ = slot.split(moved);
                held = ItemStack::new(held.id(), held.count() + moved, held.damage())
                    .expect("moved items fit the cursor");
                *target = (slot.count() > 0).then_some(slot);
            }
            *cursor = Some(held);
            true
        }
    }
}

fn same_kind(left: ItemStack, right: ItemStack) -> bool {
    left.id() == right.id() && left.damage() == right.damage()
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::items::ItemStack;

    fn stack(id: u16, count: u8) -> ItemStack {
        ItemStack::new(id, count, 0).unwrap()
    }

    fn empty_state() -> FurnaceState {
        FurnaceState::new([None; 3], 0, 0, 0).unwrap()
    }

    fn open_screen() -> FurnaceScreen {
        let mut screen = FurnaceScreen::new();
        screen.open_at([4, 64, -7]);
        screen
    }

    #[test]
    fn native_layout_matches_container_furnace_coordinates() {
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
        assert_eq!(layout.furnace[0].x, 339.0 + 56.0);
        assert_eq!(layout.furnace[0].y, 157.0 + 17.0);
        assert_eq!(layout.furnace[1].x, 339.0 + 56.0);
        assert_eq!(layout.furnace[1].y, 157.0 + 53.0);
        assert_eq!(layout.furnace[2].x, 339.0 + 116.0);
        assert_eq!(layout.furnace[2].y, 157.0 + 35.0);
        assert_eq!(layout.player[0].x, 339.0 + 8.0);
        assert_eq!(layout.player[0].y, 157.0 + 142.0);
        assert_eq!(layout.player[9].y, 157.0 + 84.0);
        assert_eq!(layout.player[35].x, 339.0 + 8.0 + 8.0 * 18.0);
        assert_eq!(layout.player[35].y, 157.0 + 120.0);
        for (width, height, scale) in [(1280, 720, 3), (640, 480, 2)] {
            let layout = native_layout(width, height, scale);
            assert_eq!(layout.panel.width, 176.0 * scale as f32);
            assert_eq!(layout.panel.height, 166.0 * scale as f32);
            assert_eq!(
                layout.panel.x + layout.panel.width / 2.0,
                (width.div_ceil(scale) / 2) as f32 * scale as f32
            );
        }
    }

    #[test]
    fn open_close_and_focus_are_gated() {
        let mut inventory = Inventory::new();
        let mut screen = FurnaceScreen::new();
        assert!(!screen.is_open());
        assert_eq!(screen.position(), None);
        assert_eq!(
            screen.escape(&mut inventory, true, false, true),
            Transition::ReleasedCapture
        );
        screen.open_at([1, 2, 3]);
        assert!(screen.is_open());
        assert_eq!(screen.position(), Some([1, 2, 3]));
        assert_eq!(
            screen.escape(&mut inventory, true, true, true),
            Transition::Unchanged
        );
        assert_eq!(
            screen.escape(&mut inventory, true, false, false),
            Transition::Unchanged
        );
        assert!(screen.is_open());
        assert_eq!(
            screen.escape(&mut inventory, true, false, true),
            Transition::Closed
        );
        assert!(!screen.is_open());
        assert_eq!(screen.position(), None);

        screen.open_at([1, 2, 3]);
        assert!(screen.focus_lost(&mut inventory));
        assert!(!screen.is_open());
        assert!(!screen.focus_lost(&mut inventory));
    }

    #[test]
    fn slot_hit_routing_covers_furnace_and_player_slots() {
        let mut screen = FurnaceScreen::new();
        let layout = native_layout(1280, 720, 3);
        assert_eq!(
            screen.hit_at(1280, 720, 3, layout.furnace[0].x, layout.furnace[0].y),
            None
        );
        screen.open_at([0, 64, 0]);
        for (index, rect) in layout.furnace.iter().enumerate() {
            assert_eq!(
                screen.hit_at(1280, 720, 3, rect.x + 1.0, rect.y + 1.0),
                Some(FurnaceHit::Furnace(index))
            );
        }
        assert_eq!(
            screen.hit_at(
                1280,
                720,
                3,
                layout.player[0].x + 1.0,
                layout.player[0].y + 1.0
            ),
            Some(FurnaceHit::Player(0))
        );
        assert_eq!(
            screen.hit_at(
                1280,
                720,
                3,
                layout.player[35].x + 1.0,
                layout.player[35].y + 1.0
            ),
            Some(FurnaceHit::Player(35))
        );
        assert_eq!(
            screen.hit_at(1280, 720, 3, layout.panel.x + 1.0, layout.panel.y + 150.0),
            None
        );
    }

    #[test]
    fn furnace_slot_clicks_route_input_fuel_and_take_only_output() {
        let mut screen = open_screen();
        let mut state = empty_state();
        screen.cursor = Some(stack(15, 3));
        assert!(screen.click_furnace(&mut state, 0, false));
        assert_eq!(state.slot(0).unwrap().id(), 15);
        assert_eq!(state.slot(0).unwrap().count(), 3);
        assert!(screen.cursor_stack().is_none());
        // Output is take-only: placing is rejected and nothing changes.
        screen.cursor = Some(stack(265, 1));
        assert!(screen.click_furnace(&mut state, 2, false));
        assert!(state.slot(2).is_none());
        assert_eq!(screen.cursor_stack(), Some(stack(265, 1)));
        // A smelted output can be taken back into an empty cursor.
        state = FurnaceState::new(
            [None, None, Some(FurnaceStack::new(265, 2, 0).unwrap())],
            0,
            0,
            0,
        )
        .unwrap();
        screen.cursor = None;
        assert!(screen.click_furnace(&mut state, 2, true));
        assert_eq!(screen.cursor_stack(), Some(stack(265, 1)));
        assert_eq!(state.slot(2).unwrap().count(), 1);
        // A matching cursor pulls the remainder out; the output never grows.
        assert!(screen.click_furnace(&mut state, 2, false));
        assert_eq!(screen.cursor_stack(), Some(stack(265, 2)));
        assert!(state.slot(2).is_none());
    }

    #[test]
    fn player_slot_clicks_share_the_inventory_cursor_model() {
        let mut screen = open_screen();
        let mut inventory = Inventory::new();
        inventory.set_slot(0, Some(stack(263, 5))).unwrap();
        assert!(screen.click_player(&mut inventory, 0, false));
        assert_eq!(screen.cursor_stack(), Some(stack(263, 5)));
        assert_eq!(inventory.stack_at(0).unwrap(), None);
        assert!(screen.click_player(&mut inventory, 9, true));
        assert_eq!(inventory.stack_at(9).unwrap(), Some(stack(263, 1)));
        assert_eq!(screen.cursor_stack(), Some(stack(263, 4)));
        screen.cursor = None;
        // Left click on an empty slot is a handled no-op; the native
        // right-click split of an empty slot with an empty cursor is not.
        assert!(screen.click_player(&mut inventory, 1, false));
        assert!(!screen.click_player(&mut inventory, 1, true));
    }

    #[test]
    fn close_is_atomic_when_the_player_inventory_is_full() {
        let mut inventory = Inventory::new();
        for slot in 0..PLAYER_SLOT_COUNT {
            inventory.set_slot(slot, Some(stack(1, 64))).unwrap();
        }
        let mut screen = open_screen();
        screen.cursor = Some(stack(263, 1));
        assert!(!screen.close(&mut inventory));
        assert!(screen.is_open());
        assert_eq!(screen.cursor_stack(), Some(stack(263, 1)));
        let mut inventory = Inventory::new();
        assert!(screen.close(&mut inventory));
        assert!(!screen.is_open());
        assert_eq!(inventory.stack_at(0).unwrap(), Some(stack(263, 1)));
    }

    #[test]
    fn native_only_furnace_stack_is_not_fabricated_or_mutated() {
        let mut screen = open_screen();
        let mut state = FurnaceState::new(
            [None, None, Some(FurnaceStack::new(265, 1, 1).unwrap())],
            0,
            0,
            0,
        )
        .unwrap();
        screen.cursor = Some(stack(265, 1));
        assert!(!screen.click_furnace(&mut state, 2, false));
        assert_eq!(state.slot(2), Some(FurnaceStack::new(265, 1, 1).unwrap()));
        assert_eq!(screen.cursor_stack(), Some(stack(265, 1)));
        let vertices = item_vertices(&state, &Inventory::new(), 854, 480, 1);
        assert_eq!(vertices.unsupported_furnace, 1);
        assert!(vertices.cubes.is_empty());
        assert!(vertices.terrain.is_empty());
        assert!(vertices.items.is_empty());
    }

    #[test]
    fn screen_slots_drive_the_accepted_runtime_state_machine() {
        use beta_viewer::furnace_runtime::{FurnaceRuntime, TICK};
        let position = [3, 70, 5];
        let mut runtime = FurnaceRuntime::new();
        runtime.ensure(position).unwrap();
        let mut screen = FurnaceScreen::new();
        screen.open_at(position);
        screen.cursor = Some(stack(15, 1));
        assert!(screen.click_furnace(runtime.state_mut(position).unwrap(), 0, false));
        screen.cursor = Some(stack(263, 1));
        assert!(screen.click_furnace(runtime.state_mut(position).unwrap(), 1, false));
        assert!(screen.cursor_stack().is_none());
        assert_eq!(runtime.advance(TICK, |pos| pos == position), 1);
        let state = runtime.state(position).unwrap();
        assert!(state.is_burning());
        assert_eq!(state.burn_time(), 1600);
        assert!(state.slot(1).is_none());
        assert_eq!(state.cook_time(), 1);
        for _ in 0..100 {
            runtime.advance(TICK * 4, |pos| pos == position);
            if runtime.state(position).unwrap().slot(2).is_some() {
                break;
            }
        }
        let state = runtime.state(position).unwrap();
        assert_eq!(state.slot(2).unwrap().id(), 265);
        assert!(state.slot(0).is_none());
        assert!(runtime.total_ticks() >= 200);
    }

    #[test]
    fn indicators_match_native_sk_b_and_c_scaling() {
        let burning = FurnaceState::new([None; 3], 800, 1600, 100).unwrap();
        assert_eq!(cook_progress_scaled(&burning, 24), 12);
        assert_eq!(burn_remaining_scaled(&burning, 12), 6);
        let almost_done = FurnaceState::new([None; 3], 1599, 1600, 199).unwrap();
        assert_eq!(cook_progress_scaled(&almost_done, 24), 23);
        assert_eq!(burn_remaining_scaled(&almost_done, 12), 11);
        // Native sk.c writes 200 when currentItemBurnTime is zero.
        let no_current = FurnaceState::new([None; 3], 100, 0, 0).unwrap();
        assert_eq!(burn_remaining_scaled(&no_current, 12), 6);
        assert_eq!(no_current.current_item_burn_time(), 0);
    }

    #[test]
    fn gui_vertices_draw_panel_then_flame_then_progress_from_furnace_atlas() {
        let state = FurnaceState::new([None; 3], 800, 1600, 100).unwrap();
        let vertices = gui_vertices(&state, 854, 480, 1);
        assert_eq!(vertices.panel.len(), 6);
        assert_eq!(&vertices.panel[0][2..], &[0.0, 0.0]);
        assert_eq!(&vertices.panel[2][2..], &[176.0 / 256.0, 166.0 / 256.0]);
        assert_eq!(vertices.indicators.len(), 12);
        let flame = &vertices.indicators[..6];
        // remaining=6: y = panel.y+42, v = 6, height = 8.
        let panel = native_layout(854, 480, 1).panel;
        assert_eq!(flame[0][1], 1.0 - (panel.y + 42.0) / 480.0 * 2.0);
        assert_eq!(flame[0][3], 6.0 / 256.0);
        let arrow = &vertices.indicators[6..];
        assert_eq!(arrow[0][2], 176.0 / 256.0);
        assert_eq!(arrow[0][3], 14.0 / 256.0);
        let unlit = gui_vertices(&empty_state(), 854, 480, 1);
        assert_eq!(unlit.indicators.len(), 6);
    }
}
