//! Single-chest container screen for the viewer (`hp`/`cd`).
//!
//! The panel is the two native `/gui/container.png` blits pinned by C01: upper
//! `176x71` at UV `(0,0)` and lower `176x96` at UV `(0,126)`, the second at
//! `y+71`. All 63 slots are drawn: 27 chest slots from [`ChestView::chest`] and
//! the 36 player slots in native container order (main inventory 27..53,
//! hotbar 54..62). Item icons, counts, durability and the cursor reuse the
//! accepted `inventory_screen` helpers; unsupported item identities stay
//! undrawn rather than being substituted.
//!
//! The screen is in-memory only: opening registers an empty compound in
//! [`ChestRuntime`], closing commits the edited tile back, and nothing is ever
//! read from or written to the world/save. Titles, hover highlight, tooltips
//! and the dark panel gradient are not implemented (no container text
//! renderer exists).

use beta_core::{
    block::BlockHit,
    items::{Inventory, ItemStack},
};
use beta_viewer::{
    chest_runtime::{ChestPos, ChestRuntime, ChestRuntimeError},
    chest_view::{self, ChestView, ChestViewError},
};

use crate::{
    hud::{Rect, quad_vertices},
    inventory_screen::{self, CountVertices},
};

/// Native chest container slots (`cd` adds 27 slots for one single chest).
pub const CHEST_SLOT_COUNT: usize = 27;
/// Player slots shown by the chest container: main inventory then hotbar.
pub const PLAYER_SLOT_COUNT: usize = 36;
/// Every chest-container slot index: `0..27` chest, `27..63` player.
pub const CONTAINER_SLOT_COUNT: usize = CHEST_SLOT_COUNT + PLAYER_SLOT_COUNT;
/// Native chest block id. The viewer registry has no mapping for it, so the
/// open path below is dormant until a future card adds one.
pub const CHEST_BLOCK_ID: u8 = 54;

/// A key transition requested by the chest screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    Unchanged,
    Closed,
}

/// Bounded chest screen: open position, live [`ChestView`] and cursor.
#[derive(Debug, Default)]
pub struct ChestScreen {
    open: bool,
    position: Option<ChestPos>,
    view: Option<ChestView>,
}

impl ChestScreen {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    /// Position of the open chest, or `None` while closed.
    #[allow(dead_code)] // part of the screen API; exercised by the unit tests
    #[must_use]
    pub fn position(&self) -> Option<ChestPos> {
        if self.open { self.position } else { None }
    }

    /// Live view of the open chest, or `None` while closed.
    #[must_use]
    pub fn view(&self) -> Option<&ChestView> {
        if self.open { self.view.as_ref() } else { None }
    }

    #[must_use]
    pub fn cursor_stack(&self) -> Option<ItemStack> {
        self.view().and_then(ChestView::cursor)
    }

    /// Register the position (if needed) and open its stored tile. An already
    /// open screen is left untouched: only one chest can be open at a time.
    pub fn open(
        &mut self,
        runtime: &mut ChestRuntime,
        position: ChestPos,
    ) -> Result<(), ChestRuntimeError> {
        if self.open {
            return Ok(());
        }
        runtime.ensure(position)?;
        let view = runtime.open(position)?;
        self.view = Some(view);
        self.position = Some(position);
        self.open = true;
        Ok(())
    }

    /// Slot under the pointer using the accepted native 18x18 hit box.
    #[must_use]
    pub fn hit_at(&self, width: u32, height: u32, scale: u32, x: f32, y: f32) -> Option<usize> {
        if !self.open {
            return None;
        }
        chest_view::hit_test(&chest_view::layout(width, height, scale), x, y)
    }

    /// Route one container click through the accepted [`ChestView`] adapter.
    /// `index` is the native container index (`0..63`).
    pub fn click(
        &mut self,
        player: &mut Inventory,
        index: usize,
        right: bool,
        shift: bool,
    ) -> Result<bool, ChestViewError> {
        match self.view.as_mut() {
            Some(view) if self.open => view.click(player, index, right, shift),
            _ => Ok(false),
        }
    }

    /// Return the cursor and commit the tile. A cursor that does not fit in
    /// the player inventory keeps the screen open and nothing is committed.
    /// Returns whether the screen closed.
    pub fn close(&mut self, runtime: &mut ChestRuntime, player: &mut Inventory) -> bool {
        let (Some(position), Some(view)) = (self.position, self.view.as_mut()) else {
            self.open = false;
            self.position = None;
            self.view = None;
            return true;
        };
        if !view.return_cursor(player) {
            return false;
        }
        if let Err(error) = runtime.commit(position, view) {
            eprintln!("viewer.chest: commit rejected: {error}");
            return false;
        }
        self.open = false;
        self.position = None;
        self.view = None;
        true
    }

    /// Native `id.a(CI)`: Escape or the inventory key closes an open chest.
    /// Keys are ignored while closed, unfocused or repeated.
    #[allow(clippy::too_many_arguments)] // mirrors the native key event fields
    pub fn key_event(
        &mut self,
        runtime: &mut ChestRuntime,
        player: &mut Inventory,
        is_e: bool,
        is_escape: bool,
        pressed: bool,
        repeat: bool,
        focused: bool,
    ) -> Transition {
        if !self.open || !focused || !pressed || repeat || !(is_e || is_escape) {
            return Transition::Unchanged;
        }
        if self.close(runtime, player) {
            Transition::Closed
        } else {
            Transition::Unchanged
        }
    }

    /// Focus loss returns the cursor, commits and closes. A full inventory
    /// keeps the screen open with the cursor intact. Returns whether closed.
    pub fn focus_lost(&mut self, runtime: &mut ChestRuntime, player: &mut Inventory) -> bool {
        if !self.open {
            return false;
        }
        let (Some(position), Some(view)) = (self.position, self.view.as_mut()) else {
            self.open = false;
            self.position = None;
            self.view = None;
            return true;
        };
        if !view.focus_lost(player) {
            return false;
        }
        if let Err(error) = runtime.commit(position, view) {
            eprintln!("viewer.chest: focus-loss commit rejected: {error}");
            return false;
        }
        self.open = false;
        self.position = None;
        self.view = None;
        true
    }
}

/// Native container slot index for a player slot, in `cd` order: main
/// inventory `27..53` gates player slots `9..35`, hotbar `54..62` gates `0..8`.
#[must_use]
pub const fn player_inventory_slot(container_slot: usize) -> Option<usize> {
    match container_slot {
        27..=53 => Some(container_slot - 18),
        54..=62 => Some(container_slot - 54),
        _ => None,
    }
}

/// Position of a chest hit, if the aimed block is a chest. Block 54 is not in
/// the viewer registry today, so [`BlockHit`] cannot carry it yet; the routing
/// stays dormant and is only pinned by unit tests.
#[must_use]
pub fn chest_open_target(hit: Option<BlockHit>) -> Option<ChestPos> {
    hit.filter(|hit| hit.id == CHEST_BLOCK_ID)
        .map(|hit| [hit.x, hit.y, hit.z])
}

/// Panel vertices for the two native `hp` blits, upper then lower.
#[derive(Debug, Clone, PartialEq)]
pub struct ChestGuiVertices {
    pub panel: Vec<[f32; 4]>,
}

/// Convert the library chest rectangle to the binary HUD rectangle.
fn rect(r: chest_view::Rect) -> Rect {
    Rect {
        x: r.x,
        y: r.y,
        width: r.width,
        height: r.height,
    }
}

#[must_use]
pub fn gui_vertices(width: u32, height: u32, scale: u32) -> ChestGuiVertices {
    let layout = chest_view::layout(width, height, scale);
    let viewport = (width, height);
    let mut panel = quad_vertices(
        rect(layout.upper),
        Rect {
            x: chest_view::UPPER_UV.0 as f32,
            y: chest_view::UPPER_UV.1 as f32,
            width: 176.0,
            height: 71.0,
        },
        viewport,
    )
    .to_vec();
    panel.extend(quad_vertices(
        rect(layout.lower),
        Rect {
            x: chest_view::LOWER_UV.0 as f32,
            y: chest_view::LOWER_UV.1 as f32,
            width: 176.0,
            height: 96.0,
        },
        viewport,
    ));
    ChestGuiVertices { panel }
}

/// Item icon passes for the 27 chest slots and 36 player slots.
pub struct ChestItemVertices {
    pub cubes: Vec<[f32; 7]>,
    pub terrain: Vec<[f32; 4]>,
    pub items: Vec<[f32; 4]>,
    pub counts: CountVertices,
    /// Chest stacks whose native identity has no supported icon path. They
    /// stay undrawn instead of being replaced.
    pub unsupported_chest: usize,
}

/// A stack that `inventory_screen::stack_vertices` is guaranteed to skip.
fn stack_unsupported(stack: ItemStack) -> bool {
    match inventory_screen::item_atlas(stack.id()) {
        Ok(inventory_screen::ItemAtlas::Items) => {
            inventory_screen::item_icon_uv(stack.id(), stack.damage()).is_err()
        }
        // Terrain may still take the full-cube branch when its flat icon is
        // missing, so it is never reported as unsupported here.
        Ok(inventory_screen::ItemAtlas::Terrain) => false,
        Err(_) => true,
    }
}

#[must_use]
pub fn item_vertices(
    view: &ChestView,
    inventory: &Inventory,
    width: u32,
    height: u32,
    scale: u32,
) -> ChestItemVertices {
    let layout = chest_view::layout(width, height, scale);
    let mut unsupported_chest = 0;
    let mut stacks = Vec::with_capacity(CONTAINER_SLOT_COUNT);
    for (index, stack) in view.chest().iter().enumerate() {
        if let Some(stack) = stack {
            if stack_unsupported(*stack) {
                unsupported_chest += 1;
            }
            stacks.push((rect(layout.slots[index]), *stack));
        }
    }
    for index in CHEST_SLOT_COUNT..CONTAINER_SLOT_COUNT {
        let Some(player_slot) = player_inventory_slot(index) else {
            continue;
        };
        if let Ok(Some(stack)) = inventory.stack_at(player_slot) {
            stacks.push((rect(layout.slots[index]), stack));
        }
    }
    let (cubes, terrain, items, counts) =
        inventory_screen::stack_vertices(stacks, width, height, scale);
    ChestItemVertices {
        cubes,
        terrain,
        items,
        counts,
        unsupported_chest,
    }
}

/// Durability overlays for chest and player stacks at their container slots.
#[must_use]
pub fn durability_vertices(
    view: &ChestView,
    inventory: &Inventory,
    width: u32,
    height: u32,
    scale: u32,
) -> Vec<[f32; 5]> {
    let layout = chest_view::layout(width, height, scale);
    let viewport = (width, height);
    let mut result = Vec::new();
    for (index, stack) in view.chest().iter().enumerate() {
        if let Some(stack) = stack {
            inventory_screen::append_durability_vertices(
                &mut result,
                *stack,
                layout.slots[index].x,
                layout.slots[index].y,
                scale,
                viewport,
            );
        }
    }
    for index in CHEST_SLOT_COUNT..CONTAINER_SLOT_COUNT {
        let Some(player_slot) = player_inventory_slot(index) else {
            continue;
        };
        if let Ok(Some(stack)) = inventory.stack_at(player_slot) {
            inventory_screen::append_durability_vertices(
                &mut result,
                stack,
                layout.slots[index].x,
                layout.slots[index].y,
                scale,
                viewport,
            );
        }
    }
    result
}

/// Cursor icon, count and cube vertices at the mouse position.
#[must_use]
pub fn cursor_vertices(
    view: Option<&ChestView>,
    width: u32,
    height: u32,
    scale: u32,
    mouse: (f32, f32),
) -> (Vec<[f32; 4]>, Vec<[f32; 4]>, CountVertices) {
    inventory_screen::cursor_vertices(
        view.and_then(ChestView::cursor),
        width,
        height,
        scale,
        mouse,
        (0.0, 0.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::{
        block::{BlockHit, BlockHitKind},
        geometry::Vec3,
        items::ItemStack,
    };
    use beta_viewer::chest_runtime::empty_chest;

    fn stack(id: u16, count: u8, damage: u16) -> ItemStack {
        ItemStack::new(id, count, damage).unwrap()
    }

    fn empty_view(position: ChestPos) -> ChestView {
        ChestView::open(&empty_chest(position)).unwrap()
    }

    fn hit(id: u8) -> BlockHit {
        BlockHit {
            x: 4,
            y: 65,
            z: -3,
            face: 1,
            position: Vec3::new(4.5, 65.5, -2.5),
            kind: BlockHitKind::FullCube,
            id,
            metadata: 0,
        }
    }

    #[test]
    fn player_container_indices_follow_the_native_chest_order() {
        assert_eq!(player_inventory_slot(27), Some(9));
        assert_eq!(player_inventory_slot(53), Some(35));
        assert_eq!(player_inventory_slot(54), Some(0));
        assert_eq!(player_inventory_slot(62), Some(8));
        assert_eq!(player_inventory_slot(26), None);
        assert_eq!(player_inventory_slot(63), None);
        // The accepted session maps a click on container 27 to player slot 9
        // and container 54 to hotbar 0.
        let mut inventory = Inventory::new();
        inventory.set_slot(9, Some(stack(3, 2, 0))).unwrap();
        let mut view = empty_view([0, 64, 0]);
        assert!(view.click(&mut inventory, 27, false, false).unwrap());
        assert_eq!(view.cursor(), Some(stack(3, 2, 0)));
        assert_eq!(inventory.stack_at(9).unwrap(), None);
        assert!(view.click(&mut inventory, 54, false, false).unwrap());
        assert_eq!(inventory.stack_at(0).unwrap(), Some(stack(3, 2, 0)));
        assert_eq!(view.cursor(), None);
    }

    #[test]
    fn chest_block_routing_is_dormant_until_block_54_is_mapped() {
        // The viewer registry has no mapping for chest block 54, so aiming
        // cannot produce this hit in the pinned scene; the guard itself is
        // pinned here instead of a playthrough.
        assert_eq!(CHEST_BLOCK_ID, 54);
        assert_eq!(chest_open_target(Some(hit(54))), Some([4, 65, -3]));
        assert_eq!(chest_open_target(Some(hit(53))), None);
        assert_eq!(chest_open_target(Some(hit(55))), None);
        assert_eq!(chest_open_target(None), None);
    }

    #[test]
    fn gui_vertices_replay_the_two_native_hp_blits() {
        for (width, height, scale) in [(854, 480, 1), (1280, 720, 2), (1280, 720, 3)] {
            let layout = chest_view::layout(width, height, scale);
            let vertices = gui_vertices(width, height, scale);
            assert_eq!(vertices.panel.len(), 12);
            let upper = &vertices.panel[..6];
            let lower = &vertices.panel[6..];
            assert_eq!(&upper[0][2..], &[0.0, 0.0]);
            assert_eq!(&upper[2][2..], &[176.0 / 256.0, 71.0 / 256.0]);
            assert_eq!(&lower[0][2..], &[0.0, 126.0 / 256.0]);
            assert_eq!(&lower[2][2..], &[176.0 / 256.0, 222.0 / 256.0]);
            let expected_upper = quad_vertices(
                rect(layout.upper),
                Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 176.0,
                    height: 71.0,
                },
                (width, height),
            );
            assert_eq!(upper, expected_upper);
            let expected_lower = quad_vertices(
                rect(layout.lower),
                Rect {
                    x: 0.0,
                    y: 126.0,
                    width: 176.0,
                    height: 96.0,
                },
                (width, height),
            );
            assert_eq!(lower, expected_lower);
            assert_eq!(layout.lower.y, layout.panel.y + 71.0 * scale as f32);
        }
    }

    #[test]
    fn item_vertices_map_63_slots_and_skip_unsupported_identities() {
        let mut view = empty_view([1, 64, 1]);
        let mut inventory = Inventory::new();
        inventory.set_slot(9, Some(stack(1, 1, 0))).unwrap();
        inventory.set_slot(0, Some(stack(260, 1, 0))).unwrap();
        // Move one stack into the chest and leave a compass (no icon path)
        // plus a damaged pickaxe in it.
        inventory.set_slot(10, Some(stack(3, 2, 0))).unwrap();
        inventory.set_slot(11, Some(stack(345, 1, 0))).unwrap();
        inventory.set_slot(12, Some(stack(277, 1, 1))).unwrap();
        for (player_slot, chest_slot) in [(10, 0), (11, 1), (12, 2)] {
            assert!(
                view.click(&mut inventory, player_slot + 18, false, false)
                    .unwrap()
            );
            assert!(
                view.click(&mut inventory, chest_slot, false, false)
                    .unwrap()
            );
        }
        let vertices = item_vertices(&view, &inventory, 854, 480, 1);
        assert_eq!(vertices.unsupported_chest, 1);
        // Dirt and stone take the full-cube path; the pickaxe and the apple
        // use the items atlas.
        assert_eq!(vertices.cubes.len(), 2 * 36);
        assert_eq!(vertices.items.len(), 2 * 6);
        assert!(vertices.terrain.is_empty());
        // Only the dirt stack (count 2) has a count overlay.
        assert_eq!(vertices.counts.shadow.len(), 6);
        assert_eq!(vertices.counts.foreground.len(), 6);
    }

    #[test]
    fn durability_covers_chest_and_player_slots() {
        let mut view = empty_view([0, 64, 0]);
        let mut inventory = Inventory::new();
        inventory.set_slot(10, Some(stack(277, 1, 2))).unwrap();
        assert!(view.click(&mut inventory, 28, false, false).unwrap());
        assert!(view.click(&mut inventory, 0, false, false).unwrap());
        // A damaged pickaxe in the hotbar as well.
        inventory.set_slot(0, Some(stack(278, 1, 3))).unwrap();
        let vertices = durability_vertices(&view, &inventory, 854, 480, 1);
        assert_eq!(vertices.len(), 2 * 18);
        let layout = chest_view::layout(854, 480, 1);
        assert_eq!(
            vertices[0][0],
            (layout.slots[0].x + 2.0) / 854.0 * 2.0 - 1.0
        );
        assert_eq!(
            vertices[18][0],
            (layout.slots[54].x + 2.0) / 854.0 * 2.0 - 1.0
        );
    }

    #[test]
    fn cursor_vertices_follow_the_carried_stack() {
        let mut view = empty_view([0, 64, 0]);
        let mut inventory = Inventory::new();
        inventory.set_slot(9, Some(stack(264, 2, 0))).unwrap();
        assert!(view.click(&mut inventory, 27, false, false).unwrap());
        assert_eq!(view.cursor(), Some(stack(264, 2, 0)));
        let (terrain, items, counts) = cursor_vertices(Some(&view), 854, 480, 1, (100.0, 120.0));
        assert!(terrain.is_empty());
        assert_eq!(items.len(), 6);
        assert_eq!(counts.shadow.len(), 6);
        assert_eq!(counts.foreground.len(), 6);
        let empty = cursor_vertices(None, 854, 480, 1, (100.0, 120.0));
        assert!(empty.0.is_empty() && empty.1.is_empty());
        assert!(empty.2.shadow.is_empty());
    }

    #[test]
    fn open_close_commits_and_focus_loss_returns_the_cursor() {
        let position = [2, 64, -5];
        let mut runtime = ChestRuntime::default();
        let mut inventory = Inventory::new();
        inventory.set_slot(9, Some(stack(3, 4, 0))).unwrap();
        let mut screen = ChestScreen::new();
        assert!(!screen.is_open());
        assert_eq!(screen.hit_at(854, 480, 1, 0.0, 0.0), None);
        screen.open(&mut runtime, position).unwrap();
        assert!(screen.is_open());
        assert_eq!(screen.position(), Some(position));
        assert!(screen.click(&mut inventory, 27, false, false).unwrap());
        assert!(screen.click(&mut inventory, 0, false, false).unwrap());
        assert_eq!(screen.cursor_stack(), None);
        // Focus loss returns nothing, commits the tile and closes.
        assert!(screen.focus_lost(&mut runtime, &mut inventory));
        assert!(!screen.is_open());
        assert_eq!(screen.position(), None);
        screen.open(&mut runtime, position).unwrap();
        assert_eq!(screen.view().unwrap().chest()[0], Some(stack(3, 4, 0)));
        // Escape closes through the key path and commits again.
        let mut empty = Inventory::new();
        assert_eq!(
            screen.key_event(&mut runtime, &mut empty, false, true, true, false, true),
            Transition::Closed
        );
        assert!(!screen.is_open());
        assert_eq!(
            screen.key_event(&mut runtime, &mut empty, false, true, true, false, true),
            Transition::Unchanged
        );
    }

    #[test]
    fn full_inventory_keeps_the_chest_open_with_its_cursor() {
        let position = [0, 64, 0];
        let mut runtime = ChestRuntime::default();
        let mut inventory = Inventory::new();
        inventory.set_slot(9, Some(stack(3, 1, 0))).unwrap();
        let mut screen = ChestScreen::new();
        screen.open(&mut runtime, position).unwrap();
        assert!(screen.click(&mut inventory, 27, false, false).unwrap());
        assert_eq!(screen.cursor_stack(), Some(stack(3, 1, 0)));
        for slot in 0..36 {
            inventory.set_slot(slot, Some(stack(1, 64, 0))).unwrap();
        }
        assert!(!screen.close(&mut runtime, &mut inventory));
        assert!(screen.is_open());
        assert_eq!(screen.cursor_stack(), Some(stack(3, 1, 0)));
        let mut empty = Inventory::new();
        assert!(screen.close(&mut runtime, &mut empty));
        assert!(!screen.is_open());
        assert_eq!(empty.stack_at(0).unwrap(), Some(stack(3, 1, 0)));
        // The item never reached the committed tile.
        assert!(
            runtime
                .open(position)
                .unwrap()
                .chest()
                .iter()
                .all(Option::is_none)
        );
    }

    #[test]
    fn e_and_escape_close_only_while_open_focused_and_not_repeated() {
        let mut runtime = ChestRuntime::default();
        let mut inventory = Inventory::new();
        let mut screen = ChestScreen::new();
        // Closed: keys stay with the normal inventory/pause path.
        for (e, escape) in [(true, false), (false, true)] {
            assert_eq!(
                screen.key_event(&mut runtime, &mut inventory, e, escape, true, false, true),
                Transition::Unchanged
            );
        }
        screen.open(&mut runtime, [0, 64, 0]).unwrap();
        assert_eq!(
            screen.key_event(&mut runtime, &mut inventory, true, false, true, true, true),
            Transition::Unchanged
        );
        assert_eq!(
            screen.key_event(
                &mut runtime,
                &mut inventory,
                true,
                false,
                true,
                false,
                false
            ),
            Transition::Unchanged
        );
        assert!(screen.is_open());
        assert_eq!(
            screen.key_event(&mut runtime, &mut inventory, true, false, true, false, true),
            Transition::Closed
        );
        assert!(!screen.is_open());
    }
}
