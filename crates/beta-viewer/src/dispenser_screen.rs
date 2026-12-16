//! Dispenser container screen for the viewer (`gq`/`sh`).
//!
//! The panel is the single native `/gui/trap.png` blit pinned by C01:
//! `176x166` at UV `(0,0)`. All 45 slots are drawn: the 9 dispenser slots and
//! the 36 player slots in native container order (main inventory 9..35,
//! hotbar 36..44 backed by player slots 0..8). Item icons, counts, durability
//! and the cursor reuse the accepted `inventory_screen` helpers; unsupported
//! item identities stay undrawn rather than being substituted.
//!
//! The 9 dispenser stacks are the in-memory `dispenser_items` side table of
//! [`crate::redstone_runtime::ViewerRedstoneRuntime`]. Nothing is read from or
//! written to the world/save. Titles, hover highlight, tooltips and the dark
//! panel gradient are not implemented (no container text renderer exists).
//!
//! Native close (`dw.a(Lgs)`) drops the carried cursor into the world; the
//! viewer uses the accepted no-loss policy instead: return it to the player
//! inventory, or keep the screen open with the cursor intact when there is no
//! room.

use beta_core::{
    block::BlockHit,
    items::{Inventory, ItemError, ItemStack},
    redstone::ItemStackCore,
};

use crate::{
    hud::{Rect, quad_vertices},
    inventory_screen::{self, CountVertices},
    redstone_runtime::ViewerRedstoneRuntime,
};

/// Dispenser storage slots (`az` holds 9 stacks).
pub const DISPENSER_SLOT_COUNT: usize = 9;
/// Player slots shown by the dispenser container: main inventory then hotbar.
pub const PLAYER_SLOT_COUNT: usize = 36;
/// Every dispenser-container slot index: `0..9` dispenser, `9..45` player.
pub const CONTAINER_SLOT_COUNT: usize = DISPENSER_SLOT_COUNT + PLAYER_SLOT_COUNT;
/// Native dispenser block id (`xq`, tile `az`).
pub const DISPENSER_BLOCK_ID: u8 = 23;
/// `/gui/trap.png` UV origin of the single dispenser-panel blit.
pub const TRAP_UV: (u32, u32) = (0, 0);
/// Native panel size in GUI pixels.
pub const PANEL_SIZE: (u32, u32) = (176, 166);

/// Errors of the bounded dispenser view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DispenserScreenError {
    Item(ItemError),
    InvalidSlot(usize),
    ShiftWhileHolding,
}

impl std::fmt::Display for DispenserScreenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Item(error) => write!(f, "item: {error}"),
            Self::InvalidSlot(slot) => write!(f, "invalid dispenser-container slot {slot}"),
            Self::ShiftWhileHolding => {
                f.write_str("shift click while holding an item is unsupported")
            }
        }
    }
}

impl std::error::Error for DispenserScreenError {}

impl From<ItemError> for DispenserScreenError {
    fn from(error: ItemError) -> Self {
        Self::Item(error)
    }
}

/// A key transition requested by the dispenser screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    Unchanged,
    Closed,
}

/// Native container slot -> player inventory slot for the dispenser container:
/// player main slots `9..35` map to `9..35`, hotbar container slots `36..44`
/// map to player hotbar `0..8`.
#[must_use]
pub const fn player_inventory_slot(container_slot: usize) -> Option<usize> {
    match container_slot {
        9..=35 => Some(container_slot),
        36..=44 => Some(container_slot - 36),
        _ => None,
    }
}

/// Position of a dispenser hit, if the aimed block is a dispenser.
#[must_use]
pub fn dispenser_open_target(hit: Option<BlockHit>) -> Option<[i32; 3]> {
    hit.filter(|hit| hit.id == DISPENSER_BLOCK_ID)
        .map(|hit| [hit.x, hit.y, hit.z])
}

/// Native `sh` slot grid in physical pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct DispenserLayout {
    pub panel: Rect,
    pub slots: [Rect; CONTAINER_SLOT_COUNT],
    pub scale: u32,
}

/// Native `gq`/`sh` geometry: a `176x166` centered panel; slot cells are the
/// native 16x16 rects at the reflected `slots.tsv` origins.
#[must_use]
pub fn layout(width: u32, height: u32, scale: u32) -> DispenserLayout {
    let scale = scale.max(1);
    let s = scale as f32;
    let logical_width = (width / scale) as i32;
    let logical_height = (height / scale) as i32;
    let x = ((logical_width - PANEL_SIZE.0 as i32) / 2) as f32 * s;
    let y = ((logical_height - PANEL_SIZE.1 as i32) / 2) as f32 * s;
    let slots = std::array::from_fn(|index| {
        let (column, row) = if index < DISPENSER_SLOT_COUNT {
            (index % 3, index / 3)
        } else if index < DISPENSER_SLOT_COUNT + 27 {
            let player = index - DISPENSER_SLOT_COUNT;
            (player % 9, player / 9)
        } else {
            (index - DISPENSER_SLOT_COUNT - 27, 0)
        };
        let (origin_x, origin_y) = if index < DISPENSER_SLOT_COUNT {
            (62 + column * 18, 17 + row * 18)
        } else if index < DISPENSER_SLOT_COUNT + 27 {
            (8 + column * 18, 84 + row * 18)
        } else {
            (8 + column * 18, 142)
        };
        Rect {
            x: x + origin_x as f32 * s,
            y: y + origin_y as f32 * s,
            width: 16.0 * s,
            height: 16.0 * s,
        }
    });
    DispenserLayout {
        panel: Rect {
            x,
            y,
            width: PANEL_SIZE.0 as f32 * s,
            height: PANEL_SIZE.1 as f32 * s,
        },
        slots,
        scale,
    }
}

/// Slot under the pointer using the native `[slot - 1, slot + 17)` GUI-pixel
/// box, i.e. the 16x16 slot cell plus a one-GUI-pixel margin on every side,
/// scaled by the integer GUI scale.
#[must_use]
pub fn hit_test(layout: &DispenserLayout, x: f32, y: f32) -> Option<usize> {
    let margin = layout.scale.max(1) as f32;
    layout.slots.iter().position(|r| {
        x >= r.x - margin
            && x < r.x + r.width + margin
            && y >= r.y - margin
            && y < r.y + r.height + margin
    })
}

/// Bounded dispenser view: 9 stacks, a cursor and ordinary click semantics.
#[derive(Debug, Clone)]
pub struct DispenserView {
    items: [Option<ItemStack>; DISPENSER_SLOT_COUNT],
    cursor: Option<ItemStack>,
    closed: bool,
}

impl DispenserView {
    /// Convert the redstone runtime's side table into a view. Every stack must
    /// be a supported item with a positive, bounded count and damage; the
    /// conversion is all-or-nothing.
    pub fn open(
        items: [Option<ItemStackCore>; DISPENSER_SLOT_COUNT],
    ) -> Result<Self, DispenserScreenError> {
        let mut converted = [None; DISPENSER_SLOT_COUNT];
        for (index, stack) in items.into_iter().enumerate() {
            converted[index] = match stack {
                None => None,
                Some(core) => Some(core_to_stack(core)?),
            };
        }
        Ok(Self {
            items: converted,
            cursor: None,
            closed: false,
        })
    }

    /// Starts from already-validated stacks (unit tests and shifted transfers).
    #[cfg(test)]
    fn from_stacks(items: [Option<ItemStack>; DISPENSER_SLOT_COUNT]) -> Self {
        Self {
            items,
            cursor: None,
            closed: false,
        }
    }

    #[must_use]
    pub const fn items(&self) -> &[Option<ItemStack>; DISPENSER_SLOT_COUNT] {
        &self.items
    }

    #[must_use]
    pub const fn cursor(&self) -> Option<ItemStack> {
        self.cursor
    }

    /// The side-table representation written back on close.
    #[must_use]
    pub fn core_items(&self) -> [Option<ItemStackCore>; DISPENSER_SLOT_COUNT] {
        std::array::from_fn(|index| self.items[index].map(stack_to_core))
    }

    fn target(
        &self,
        player: &Inventory,
        index: usize,
    ) -> Result<Option<ItemStack>, DispenserScreenError> {
        if index < DISPENSER_SLOT_COUNT {
            return Ok(self.items[index]);
        }
        let slot = player_inventory_slot(index).ok_or(DispenserScreenError::InvalidSlot(index))?;
        Ok(player.stack_at(slot)?)
    }

    /// One ordinary click on a native container index (`0..45`). The whole
    /// click is a transaction: an invalid index or stack leaves both the view
    /// and the player inventory unchanged.
    pub fn click(
        &mut self,
        player: &mut Inventory,
        index: usize,
        right: bool,
        shift: bool,
    ) -> Result<bool, DispenserScreenError> {
        if self.closed {
            return Ok(false);
        }
        let mut next_player = player.clone();
        let mut next_items = self.items;
        let mut next_cursor = self.cursor;
        let target = self.target(player, index)?;
        if shift {
            if next_cursor.is_some() {
                return Err(DispenserScreenError::ShiftWhileHolding);
            }
            let Some(stack) = target else {
                return Ok(false);
            };
            if index < DISPENSER_SLOT_COUNT {
                next_items[index] = insert_into_player(&mut next_player, stack);
            } else {
                let slot = player_inventory_slot(index).expect("validated player slot");
                next_player.set_slot(slot, None)?;
                let leftover = insert_into_dispenser(&mut next_items, stack);
                next_player.set_slot(slot, leftover)?;
            }
        } else {
            match (next_cursor, target) {
                (None, None) => {}
                (None, Some(mut slot)) => {
                    let amount = if right {
                        slot.count().div_ceil(2)
                    } else {
                        slot.count()
                    };
                    let picked = slot.split(amount)?;
                    next_cursor = Some(picked);
                    next_items_or_player(
                        &mut next_items,
                        &mut next_player,
                        index,
                        if slot.count() == 0 { None } else { Some(slot) },
                    )?;
                }
                (Some(mut held), None) => {
                    let amount = if right { 1 } else { held.count() };
                    let placed = held.split(amount)?;
                    next_cursor = if held.count() == 0 { None } else { Some(held) };
                    next_items_or_player(&mut next_items, &mut next_player, index, Some(placed))?;
                }
                (Some(mut held), Some(slot))
                    if held.id() == slot.id() && held.damage() == slot.damage() =>
                {
                    let amount =
                        (if right { 1 } else { held.count() }).min(slot.max_stack() - slot.count());
                    if amount > 0 {
                        let _ = held.split(amount)?;
                        next_items_or_player(
                            &mut next_items,
                            &mut next_player,
                            index,
                            Some(ItemStack::new(
                                slot.id(),
                                slot.count() + amount,
                                slot.damage(),
                            )?),
                        )?;
                        next_cursor = if held.count() == 0 { None } else { Some(held) };
                    }
                }
                (Some(held), Some(slot)) => {
                    next_items_or_player(&mut next_items, &mut next_player, index, Some(held))?;
                    next_cursor = Some(slot);
                }
            }
        }
        let after = (next_items, next_cursor, next_player);
        if after == (self.items, self.cursor, player.clone()) {
            return Ok(false);
        }
        self.items = after.0;
        self.cursor = after.1;
        *player = after.2;
        Ok(true)
    }

    /// Return the carried cursor stack to the player inventory. The cursor is
    /// cleared only when the whole stack was inserted; a full inventory leaves
    /// the view and the cursor unchanged. Returns whether no cursor remains.
    pub fn return_cursor(&mut self, player: &mut Inventory) -> bool {
        let Some(cursor) = self.cursor else {
            return true;
        };
        let mut incoming = Some(cursor);
        if !matches!(player.insert(&mut incoming), Ok(true)) {
            return false;
        }
        self.cursor = None;
        true
    }

    /// Focus loss: return the cursor and close. A full inventory keeps the
    /// view open with the cursor intact. Returns whether the view is closed.
    pub fn focus_lost(&mut self, player: &mut Inventory) -> bool {
        if !self.return_cursor(player) {
            return false;
        }
        self.closed = true;
        true
    }
}

fn core_to_stack(core: ItemStackCore) -> Result<ItemStack, DispenserScreenError> {
    let id = u16::try_from(core.id).map_err(|_| ItemError::UnsupportedItem(0))?;
    let count =
        u8::try_from(core.count).map_err(|_| ItemError::InvalidCount { count: 0, max: 64 })?;
    let damage = u16::try_from(core.damage).map_err(|_| ItemError::UnsupportedDamage(0))?;
    Ok(ItemStack::new(id, count, damage)?)
}

fn stack_to_core(stack: ItemStack) -> ItemStackCore {
    ItemStackCore {
        id: i32::from(stack.id()),
        count: i32::from(stack.count()),
        damage: i32::from(stack.damage()),
    }
}

fn next_items_or_player(
    items: &mut [Option<ItemStack>; DISPENSER_SLOT_COUNT],
    player: &mut Inventory,
    index: usize,
    item: Option<ItemStack>,
) -> Result<(), DispenserScreenError> {
    if index < DISPENSER_SLOT_COUNT {
        items[index] = item;
        return Ok(());
    }
    let slot = player_inventory_slot(index).ok_or(DispenserScreenError::InvalidSlot(index))?;
    player.set_slot(slot, item)?;
    Ok(())
}

/// Merge-then-first-empty insertion into the player inventory (main `9..35`,
/// then hotbar `0..8`). Returns the leftover that did not fit.
fn insert_into_player(player: &mut Inventory, mut stack: ItemStack) -> Option<ItemStack> {
    for slot in (9..36).chain(0..9) {
        merge_slot(player, slot, &mut stack);
        if stack.count() == 0 {
            return None;
        }
    }
    for slot in (9..36).chain(0..9) {
        if player.stack_at(slot).ok().flatten().is_none() {
            let _ = player.set_slot(slot, Some(stack));
            return None;
        }
    }
    Some(stack)
}

/// Merge-then-first-empty insertion into the 9 dispenser slots.
fn insert_into_dispenser(
    items: &mut [Option<ItemStack>; DISPENSER_SLOT_COUNT],
    mut stack: ItemStack,
) -> Option<ItemStack> {
    for slot in items.iter_mut() {
        merge_into(slot, &mut stack);
        if stack.count() == 0 {
            return None;
        }
    }
    for slot in items.iter_mut() {
        if slot.is_none() {
            *slot = Some(stack);
            return None;
        }
    }
    Some(stack)
}

fn merge_slot(player: &mut Inventory, index: usize, incoming: &mut ItemStack) {
    if let Ok(mut slot) = player.stack_at(index) {
        merge_into(&mut slot, incoming);
        // stack_at/set_slot on the same validated index cannot fail.
        let _ = player.set_slot(index, slot);
    }
}

fn merge_into(slot: &mut Option<ItemStack>, incoming: &mut ItemStack) {
    let Some(existing) = *slot else {
        return;
    };
    if existing.id() != incoming.id() || existing.damage() != incoming.damage() {
        return;
    }
    let room = existing.max_stack().saturating_sub(existing.count());
    let amount = room.min(incoming.count());
    if amount == 0 {
        return;
    }
    if let Ok(taken) = incoming.split(amount)
        && let Ok(merged) = ItemStack::new(
            existing.id(),
            existing.count() + taken.count(),
            existing.damage(),
        )
    {
        *slot = Some(merged);
    }
}

/// Bounded dispenser screen: open position and live [`DispenserView`].
#[derive(Debug, Default)]
pub struct DispenserScreen {
    open: bool,
    position: Option<[i32; 3]>,
    view: Option<DispenserView>,
}

impl DispenserScreen {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.open
    }

    /// Position of the open dispenser, or `None` while closed.
    #[allow(dead_code)] // part of the screen API; exercised by the unit tests
    #[must_use]
    pub fn position(&self) -> Option<[i32; 3]> {
        if self.open { self.position } else { None }
    }

    /// Live view of the open dispenser, or `None` while closed.
    #[must_use]
    pub fn view(&self) -> Option<&DispenserView> {
        if self.open { self.view.as_ref() } else { None }
    }

    #[must_use]
    pub fn cursor_stack(&self) -> Option<ItemStack> {
        self.view().and_then(DispenserView::cursor)
    }

    /// Load the 9 in-memory stacks of `position` and open the screen. An
    /// already open screen is left untouched: only one dispenser can be open.
    pub fn open(
        &mut self,
        runtime: &mut ViewerRedstoneRuntime,
        position: [i32; 3],
    ) -> Result<(), DispenserScreenError> {
        if self.open {
            return Ok(());
        }
        let view =
            DispenserView::open(runtime.dispenser_items((position[0], position[1], position[2])))?;
        self.view = Some(view);
        self.position = Some(position);
        self.open = true;
        Ok(())
    }

    /// Slot under the pointer using the native 18x18 hit box.
    #[must_use]
    pub fn hit_at(&self, width: u32, height: u32, scale: u32, x: f32, y: f32) -> Option<usize> {
        if !self.open {
            return None;
        }
        hit_test(&layout(width, height, scale), x, y)
    }

    /// Route one container click through the bounded view.
    pub fn click(
        &mut self,
        player: &mut Inventory,
        index: usize,
        right: bool,
        shift: bool,
    ) -> Result<bool, DispenserScreenError> {
        match self.view.as_mut() {
            Some(view) if self.open => view.click(player, index, right, shift),
            _ => Ok(false),
        }
    }

    /// Return the cursor and commit the 9 stacks to the runtime. A cursor that
    /// does not fit in the player inventory keeps the screen open and nothing
    /// is committed. Returns whether the screen closed.
    pub fn close(&mut self, runtime: &mut ViewerRedstoneRuntime, player: &mut Inventory) -> bool {
        let (Some(position), Some(view)) = (self.position, self.view.as_mut()) else {
            self.open = false;
            self.position = None;
            self.view = None;
            return true;
        };
        if !view.return_cursor(player) {
            return false;
        }
        runtime.set_dispenser_items((position[0], position[1], position[2]), view.core_items());
        self.open = false;
        self.position = None;
        self.view = None;
        true
    }

    /// Native `id.a(CI)`: Escape or the inventory key closes an open screen.
    /// Keys are ignored while closed, unfocused or repeated.
    #[allow(clippy::too_many_arguments)] // mirrors the native key event fields
    pub fn key_event(
        &mut self,
        runtime: &mut ViewerRedstoneRuntime,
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
    pub fn focus_lost(
        &mut self,
        runtime: &mut ViewerRedstoneRuntime,
        player: &mut Inventory,
    ) -> bool {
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
        runtime.set_dispenser_items((position[0], position[1], position[2]), view.core_items());
        self.open = false;
        self.position = None;
        self.view = None;
        true
    }
}

/// Panel vertices for the single native `gq` blit of `/gui/trap.png`.
#[derive(Debug, Clone, PartialEq)]
pub struct DispenserGuiVertices {
    pub panel: Vec<[f32; 4]>,
}

#[must_use]
pub fn gui_vertices(width: u32, height: u32, scale: u32) -> DispenserGuiVertices {
    let layout = layout(width, height, scale);
    let panel = quad_vertices(
        layout.panel,
        Rect {
            x: TRAP_UV.0 as f32,
            y: TRAP_UV.1 as f32,
            width: PANEL_SIZE.0 as f32,
            height: PANEL_SIZE.1 as f32,
        },
        (width, height),
    )
    .to_vec();
    DispenserGuiVertices { panel }
}

/// Item icon passes for the 9 dispenser slots and 36 player slots.
pub struct DispenserItemVertices {
    pub cubes: Vec<[f32; 7]>,
    pub terrain: Vec<[f32; 4]>,
    pub items: Vec<[f32; 4]>,
    pub counts: CountVertices,
    /// Dispenser stacks whose native identity has no supported icon path.
    /// They stay undrawn instead of being replaced.
    pub unsupported: usize,
}

fn stack_unsupported(stack: ItemStack) -> bool {
    match inventory_screen::item_atlas(stack.id()) {
        Ok(inventory_screen::ItemAtlas::Items) => {
            inventory_screen::item_icon_uv(stack.id(), stack.damage()).is_err()
        }
        Ok(inventory_screen::ItemAtlas::Terrain) => false,
        Err(_) => true,
    }
}

#[must_use]
pub fn item_vertices(
    view: &DispenserView,
    inventory: &Inventory,
    width: u32,
    height: u32,
    scale: u32,
) -> DispenserItemVertices {
    let layout = layout(width, height, scale);
    let mut unsupported = 0;
    let mut stacks = Vec::with_capacity(CONTAINER_SLOT_COUNT);
    for (index, stack) in view.items().iter().enumerate() {
        if let Some(stack) = stack {
            if stack_unsupported(*stack) {
                unsupported += 1;
            }
            stacks.push((layout.slots[index], *stack));
        }
    }
    for index in DISPENSER_SLOT_COUNT..CONTAINER_SLOT_COUNT {
        let Some(player_slot) = player_inventory_slot(index) else {
            continue;
        };
        if let Ok(Some(stack)) = inventory.stack_at(player_slot) {
            stacks.push((layout.slots[index], stack));
        }
    }
    let (cubes, terrain, items, counts) =
        inventory_screen::stack_vertices(stacks, width, height, scale);
    DispenserItemVertices {
        cubes,
        terrain,
        items,
        counts,
        unsupported,
    }
}

/// Durability overlays for dispenser and player stacks at their slots.
#[must_use]
pub fn durability_vertices(
    view: &DispenserView,
    inventory: &Inventory,
    width: u32,
    height: u32,
    scale: u32,
) -> Vec<[f32; 5]> {
    let layout = layout(width, height, scale);
    let viewport = (width, height);
    let mut result = Vec::new();
    for (index, stack) in view.items().iter().enumerate() {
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
    for index in DISPENSER_SLOT_COUNT..CONTAINER_SLOT_COUNT {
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
    view: Option<&DispenserView>,
    width: u32,
    height: u32,
    scale: u32,
    mouse: (f32, f32),
) -> (Vec<[f32; 4]>, Vec<[f32; 4]>, CountVertices) {
    inventory_screen::cursor_vertices(
        view.and_then(DispenserView::cursor),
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
        items::Inventory,
    };

    const SLOTS_TSV: &str = include_str!("../../../tests/fixtures/dispenser_gui/slots.tsv");
    const LAYOUT_TSV: &str = include_str!("../../../tests/fixtures/dispenser_gui/layout.tsv");
    const BEHAVIOR_TSV: &str = include_str!("../../../tests/fixtures/dispenser_gui/behavior.tsv");

    fn stack(id: u16, count: u8, damage: u16) -> ItemStack {
        ItemStack::new(id, count, damage).unwrap()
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

    fn fixture_slot_rows() -> Vec<(usize, i32, i32)> {
        SLOTS_TSV
            .lines()
            .filter(|line| !line.starts_with('#'))
            .map(|line| {
                let fields: Vec<&str> = line.split('\t').collect();
                assert_eq!(fields.len(), 4, "bad slots row {line}");
                assert_eq!(fields[0], "dispenser");
                (
                    fields[1].parse().unwrap(),
                    fields[2].parse().unwrap(),
                    fields[3].parse().unwrap(),
                )
            })
            .collect()
    }

    fn fixture_layout_rows() -> Vec<Vec<String>> {
        LAYOUT_TSV
            .lines()
            .filter(|line| !line.starts_with('#'))
            .map(|line| line.split('\t').map(str::to_owned).collect())
            .collect()
    }

    /// `count:damage:id` (native field order) or `-` per stack.
    fn parse_stack(text: &str) -> Option<ItemStack> {
        if text == "-" {
            return None;
        }
        let fields: Vec<&str> = text.split(':').collect();
        assert_eq!(fields.len(), 3, "bad stack {text}");
        let count: u8 = fields[0].parse().unwrap();
        let damage: u16 = fields[1].parse().unwrap();
        let id: u16 = fields[2].parse().unwrap();
        Some(ItemStack::new(id, count, damage).unwrap())
    }

    fn parse_stacks(text: &str, count: usize) -> Vec<Option<ItemStack>> {
        let rows: Vec<_> = text.split(',').map(parse_stack).collect();
        assert_eq!(rows.len(), count);
        rows
    }

    #[derive(Debug)]
    struct BehaviorRow {
        name: String,
        cursor: Option<ItemStack>,
        dispenser: Vec<Option<ItemStack>>,
        player: Vec<Option<ItemStack>>,
        dropped: Option<ItemStack>,
        drop_calls: u32,
    }

    fn fixture_behavior() -> Vec<BehaviorRow> {
        BEHAVIOR_TSV
            .lines()
            .filter(|line| !line.starts_with('#'))
            .map(|line| {
                let fields: Vec<&str> = line.split('\t').collect();
                assert_eq!(fields.len(), 6, "bad behavior row {line}");
                let cursor = parse_stacks(fields[1], 1)[0];
                let dispenser = parse_stacks(fields[2], DISPENSER_SLOT_COUNT);
                let player = parse_stacks(fields[3], PLAYER_SLOT_COUNT);
                let dropped = parse_stacks(fields[4], 1)[0];
                BehaviorRow {
                    name: fields[0].to_owned(),
                    cursor,
                    dispenser,
                    player,
                    dropped,
                    drop_calls: fields[5].parse().unwrap(),
                }
            })
            .collect()
    }

    fn row<'a>(rows: &'a [BehaviorRow], name: &str) -> &'a BehaviorRow {
        rows.iter().find(|row| row.name == name).unwrap()
    }

    #[test]
    fn layout_matches_every_native_fixture_row() {
        for (index, (slot, x, y)) in fixture_slot_rows().into_iter().enumerate() {
            assert_eq!(slot, index, "fixture rows must be ordered");
            let layout = layout(854, 480, 1);
            let cell = layout.slots[index];
            // Panel origin for 854x480 at scale 1: ((854-176)/2, (480-166)/2).
            assert_eq!(cell.x, 339.0 + x as f32);
            assert_eq!(cell.y, 157.0 + y as f32);
            assert_eq!(cell.width, 16.0);
            assert_eq!(cell.height, 16.0);
        }
        let rows = fixture_layout_rows();
        assert_eq!(rows[0], ["screen", "176", "166", "0"]);
        assert_eq!(
            rows[1],
            ["draw", "gui/trap.png", "0", "0", "176", "166", "0", "0"]
        );
        assert_eq!(rows[2], ["title", "Dispenser", "60", "6", "constant"]);
        assert_eq!(rows[3], ["title", "Inventory", "8", "72", "player_name"]);
    }

    #[test]
    fn scales_center_the_native_panel_and_hit_test_the_18x18_box() {
        for (width, height, scale) in [(854, 480, 1), (1280, 720, 2), (1280, 720, 3)] {
            let layout = layout(width, height, scale);
            let s = scale as f32;
            assert_eq!(
                layout.panel.x,
                ((width / scale) as i32 - 176).div_euclid(2) as f32 * s
            );
            assert_eq!(
                layout.panel.y,
                ((height / scale) as i32 - 166).div_euclid(2) as f32 * s
            );
            assert_eq!(layout.panel.width, 176.0 * s);
            assert_eq!(layout.panel.height, 166.0 * s);
            let first = layout.slots[0];
            // The native hit box is [slot-1, slot+17) in GUI pixels.
            assert_eq!(hit_test(&layout, first.x - s, first.y - s), Some(0));
            assert_eq!(
                hit_test(&layout, first.x + first.width + s - 0.5, first.y),
                Some(0)
            );
            assert_eq!(hit_test(&layout, first.x - s - 0.5, first.y), None);
            assert_eq!(hit_test(&layout, first.x, first.y - s - 0.5), None);
            // A 16x16-only hit box would reject these margin points.
            assert_eq!(hit_test(&layout, first.x - s, first.y), Some(0));
            assert_eq!(
                hit_test(&layout, first.x, first.y + first.height + s - 0.5),
                Some(0)
            );
        }
    }

    #[test]
    fn player_slot_mapping_matches_the_native_container_order() {
        assert_eq!(player_inventory_slot(0), None);
        assert_eq!(player_inventory_slot(8), None);
        assert_eq!(player_inventory_slot(9), Some(9));
        assert_eq!(player_inventory_slot(35), Some(35));
        assert_eq!(player_inventory_slot(36), Some(0));
        assert_eq!(player_inventory_slot(44), Some(8));
        assert_eq!(player_inventory_slot(45), None);
    }

    #[test]
    fn dispenser_block_routing_accepts_only_block_23() {
        assert_eq!(DISPENSER_BLOCK_ID, 23);
        assert_eq!(dispenser_open_target(Some(hit(23))), Some([4, 65, -3]));
        assert_eq!(dispenser_open_target(Some(hit(54))), None);
        assert_eq!(dispenser_open_target(Some(hit(22))), None);
        assert_eq!(dispenser_open_target(None), None);
    }

    #[test]
    fn click_scenarios_replay_the_native_behavior_fixture() {
        let rows = fixture_behavior();
        let replay = |name: &str| -> (Option<ItemStack>, Vec<Option<ItemStack>>, Inventory) {
            let mut view = DispenserView::from_stacks([None; DISPENSER_SLOT_COUNT]);
            let mut player = Inventory::new();
            match name {
                "left_move" => {
                    view.items[0] = Some(stack(1, 9, 0));
                    view.click(&mut player, 0, false, false).unwrap();
                    view.click(&mut player, 36, false, false).unwrap();
                }
                "right_split" => {
                    view.items[0] = Some(stack(1, 9, 0));
                    view.click(&mut player, 0, true, false).unwrap();
                    view.click(&mut player, 36, true, false).unwrap();
                }
                "merge" => {
                    view.items[0] = Some(stack(1, 20, 0));
                    player.set_slot(0, Some(stack(1, 60, 0))).unwrap();
                    view.click(&mut player, 0, false, false).unwrap();
                    view.click(&mut player, 36, false, false).unwrap();
                }
                "left_swap" => {
                    view.items[0] = Some(stack(1, 20, 0));
                    player.set_slot(0, Some(stack(3, 4, 0))).unwrap();
                    view.click(&mut player, 0, false, false).unwrap();
                    view.click(&mut player, 36, false, false).unwrap();
                }
                "right_swap" => {
                    view.items[0] = Some(stack(1, 20, 0));
                    player.set_slot(0, Some(stack(3, 4, 0))).unwrap();
                    view.click(&mut player, 0, true, false).unwrap();
                    view.click(&mut player, 36, true, false).unwrap();
                }
                "full_stack" => {
                    view.items[0] = Some(stack(1, 20, 0));
                    player.set_slot(0, Some(stack(1, 64, 0))).unwrap();
                    view.click(&mut player, 0, false, false).unwrap();
                    view.click(&mut player, 36, true, false).unwrap();
                }
                "tool_move" => {
                    view.items[0] = Some(stack(267, 1, 3));
                    view.click(&mut player, 0, false, false).unwrap();
                    view.click(&mut player, 36, false, false).unwrap();
                }
                "main_slot_mapping" => {
                    player.set_slot(9, Some(stack(3, 7, 0))).unwrap();
                    view.click(&mut player, 9, false, false).unwrap();
                    view.click(&mut player, 0, false, false).unwrap();
                }
                other => panic!("scenario {other} is not a bounded viewer click"),
            }
            let player_rows: Vec<_> = (0..PLAYER_SLOT_COUNT)
                .map(|index| player.stack_at(index).unwrap())
                .collect();
            (view.cursor(), view.items().to_vec(), {
                let mut copy = Inventory::new();
                for (index, row) in player_rows.iter().enumerate() {
                    copy.set_slot(index, *row).unwrap();
                }
                copy
            })
        };
        for name in [
            "left_move",
            "right_split",
            "merge",
            "left_swap",
            "right_swap",
            "full_stack",
            "tool_move",
            "main_slot_mapping",
        ] {
            let native = row(&rows, name);
            let (cursor, dispenser, player) = replay(name);
            assert_eq!(cursor, native.cursor, "{name} cursor");
            assert_eq!(dispenser, native.dispenser, "{name} dispenser");
            let player_rows: Vec<_> = (0..PLAYER_SLOT_COUNT)
                .map(|index| player.stack_at(index).unwrap())
                .collect();
            assert_eq!(player_rows, native.player, "{name} player");
        }
    }

    #[test]
    fn native_close_drops_the_cursor_but_the_viewer_returns_it() {
        let rows = fixture_behavior();
        let native = row(&rows, "close_drop");
        let mut view = DispenserView::from_stacks([None; DISPENSER_SLOT_COUNT]);
        let mut player = Inventory::new();
        view.cursor = Some(stack(264, 1, 0));
        assert!(view.return_cursor(&mut player));
        assert_eq!(view.cursor(), None);
        // Native dropped the stack into the world; the viewer put it into the
        // first free player slot instead, with the exact same stack.
        assert_eq!(player.stack_at(0).unwrap(), native.dropped);
        assert_eq!(native.drop_calls, 1);
    }

    #[test]
    fn full_inventory_keeps_the_screen_open_with_its_cursor() {
        let runtime = &mut ViewerRedstoneRuntime::new(0);
        let mut player = Inventory::new();
        let mut screen = DispenserScreen::new();
        screen.open(runtime, [1, 64, 2]).unwrap();
        screen.view.as_mut().unwrap().cursor = Some(stack(3, 1, 0));
        for slot in 0..36 {
            player.set_slot(slot, Some(stack(1, 64, 0))).unwrap();
        }
        assert!(!screen.close(runtime, &mut player));
        assert!(screen.is_open());
        assert_eq!(screen.cursor_stack(), Some(stack(3, 1, 0)));
        let mut empty = Inventory::new();
        assert!(screen.close(runtime, &mut empty));
        assert!(!screen.is_open());
        assert_eq!(empty.stack_at(0).unwrap(), Some(stack(3, 1, 0)));
        assert!(
            runtime
                .dispenser_items((1, 64, 2))
                .iter()
                .all(Option::is_none)
        );
    }

    #[test]
    fn open_close_round_trips_the_runtime_side_table() {
        let runtime = &mut ViewerRedstoneRuntime::new(0);
        runtime.set_dispenser_items(
            (2, 64, -5),
            [
                Some(ItemStackCore::new(3, 4, 0)),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            ],
        );
        let mut player = Inventory::new();
        let mut screen = DispenserScreen::new();
        assert!(!screen.is_open());
        assert_eq!(screen.hit_at(854, 480, 1, 0.0, 0.0), None);
        screen.open(runtime, [2, 64, -5]).unwrap();
        assert!(screen.is_open());
        assert_eq!(screen.position(), Some([2, 64, -5]));
        assert_eq!(screen.view().unwrap().items()[0], Some(stack(3, 4, 0)));
        // Pick the stack up and put it into the player main slot 9.
        assert!(screen.click(&mut player, 0, false, false).unwrap());
        assert!(screen.click(&mut player, 9, false, false).unwrap());
        assert_eq!(player.stack_at(9).unwrap(), Some(stack(3, 4, 0)));
        assert_eq!(
            screen.key_event(runtime, &mut player, false, true, true, false, true),
            Transition::Closed
        );
        assert!(!screen.is_open());
        assert!(
            runtime
                .dispenser_items((2, 64, -5))
                .iter()
                .all(Option::is_none)
        );
    }

    #[test]
    fn invalid_slot_is_rejected_atomically() {
        let mut view = DispenserView::from_stacks([None; DISPENSER_SLOT_COUNT]);
        let mut player = Inventory::new();
        player.set_slot(9, Some(stack(1, 2, 0))).unwrap();
        view.items[0] = Some(stack(3, 1, 0));
        view.cursor = Some(stack(4, 5, 0));
        let before = (view.items, view.cursor, player.clone());
        assert_eq!(
            view.click(&mut player, CONTAINER_SLOT_COUNT, false, false),
            Err(DispenserScreenError::InvalidSlot(CONTAINER_SLOT_COUNT))
        );
        assert_eq!((view.items, view.cursor, player), before);
    }

    #[test]
    fn invalid_native_stack_is_rejected_on_open() {
        for core in [
            ItemStackCore::new(-1, 1, 0),
            ItemStackCore::new(1, 0, 0),
            ItemStackCore::new(1, 1, -1),
            ItemStackCore::new(1, 1, 9999),
            ItemStackCore::new(32000, 1, 0),
        ] {
            let mut items = [None; DISPENSER_SLOT_COUNT];
            items[3] = Some(core);
            assert!(
                DispenserView::open(items).is_err(),
                "{core:?} must be rejected"
            );
        }
        let mut items = [None; DISPENSER_SLOT_COUNT];
        items[3] = Some(ItemStackCore::new(1, 5, 0));
        assert_eq!(
            DispenserView::open(items).unwrap().items()[3],
            Some(stack(1, 5, 0))
        );
    }

    #[test]
    fn shift_click_moves_between_the_dispenser_and_player() {
        let mut view = DispenserView::from_stacks([None; DISPENSER_SLOT_COUNT]);
        let mut player = Inventory::new();
        view.items[0] = Some(stack(1, 10, 0));
        player.set_slot(9, Some(stack(1, 60, 0))).unwrap();
        // Dispenser -> player: merges into the existing main stack, then the
        // remainder fills the next empty main slot in the same click.
        assert!(view.click(&mut player, 0, false, true).unwrap());
        assert_eq!(player.stack_at(9).unwrap(), Some(stack(1, 64, 0)));
        assert_eq!(player.stack_at(10).unwrap(), Some(stack(1, 6, 0)));
        assert_eq!(view.items()[0], None);
        // Player -> dispenser: the 64-stack fills the first empty dispenser slot.
        assert!(view.click(&mut player, 9, false, true).unwrap());
        assert_eq!(view.items()[0], Some(stack(1, 64, 0)));
        assert_eq!(player.stack_at(9).unwrap(), None);
        // Shift while holding a cursor is rejected.
        view.cursor = Some(stack(5, 1, 0));
        assert_eq!(
            view.click(&mut player, 9, false, true),
            Err(DispenserScreenError::ShiftWhileHolding)
        );
    }

    #[test]
    fn e_and_escape_close_only_while_open_focused_and_not_repeated() {
        let runtime = &mut ViewerRedstoneRuntime::new(0);
        let mut player = Inventory::new();
        let mut screen = DispenserScreen::new();
        for (e, escape) in [(true, false), (false, true)] {
            assert_eq!(
                screen.key_event(runtime, &mut player, e, escape, true, false, true),
                Transition::Unchanged
            );
        }
        screen.open(runtime, [0, 64, 0]).unwrap();
        assert_eq!(
            screen.key_event(runtime, &mut player, true, false, true, true, true),
            Transition::Unchanged
        );
        assert_eq!(
            screen.key_event(runtime, &mut player, true, false, true, false, false),
            Transition::Unchanged
        );
        assert!(screen.is_open());
        assert_eq!(
            screen.key_event(runtime, &mut player, true, false, true, false, true),
            Transition::Closed
        );
        assert!(!screen.is_open());
    }

    #[test]
    fn focus_loss_returns_the_cursor_and_commits() {
        let runtime = &mut ViewerRedstoneRuntime::new(0);
        let mut player = Inventory::new();
        let mut screen = DispenserScreen::new();
        screen.open(runtime, [0, 64, 0]).unwrap();
        screen.view.as_mut().unwrap().items[0] = Some(stack(3, 3, 0));
        screen.view.as_mut().unwrap().cursor = Some(stack(5, 2, 0));
        assert!(screen.focus_lost(runtime, &mut player));
        assert!(!screen.is_open());
        assert_eq!(player.stack_at(0).unwrap(), Some(stack(5, 2, 0)));
        assert_eq!(
            runtime.dispenser_items((0, 64, 0))[0],
            Some(ItemStackCore::new(3, 3, 0))
        );
    }

    #[test]
    fn gui_vertices_are_the_single_native_trap_blit() {
        for (width, height, scale) in [(854, 480, 1), (1280, 720, 2), (1280, 720, 3)] {
            let layout = layout(width, height, scale);
            let vertices = gui_vertices(width, height, scale);
            assert_eq!(vertices.panel.len(), 6);
            assert_eq!(&vertices.panel[0][2..], &[0.0, 0.0]);
            assert_eq!(&vertices.panel[2][2..], &[176.0 / 256.0, 166.0 / 256.0]);
            assert_eq!(
                vertices.panel,
                quad_vertices(
                    layout.panel,
                    Rect {
                        x: 0.0,
                        y: 0.0,
                        width: 176.0,
                        height: 166.0
                    },
                    (width, height)
                )
            );
        }
    }

    #[test]
    fn item_and_durability_vertices_map_45_slots() {
        let mut view = DispenserView::from_stacks([None; DISPENSER_SLOT_COUNT]);
        let mut player = Inventory::new();
        view.items[0] = Some(stack(3, 2, 0)); // dirt cube with a count
        view.items[1] = Some(stack(345, 1, 0)); // compass: no icon path
        view.items[2] = Some(stack(277, 1, 2)); // damaged pickaxe: durability
        player.set_slot(9, Some(stack(260, 1, 0))).unwrap();
        let vertices = item_vertices(&view, &player, 854, 480, 1);
        assert_eq!(vertices.unsupported, 1);
        assert_eq!(vertices.cubes.len(), 36);
        assert_eq!(vertices.items.len(), 2 * 6);
        assert!(vertices.terrain.is_empty());
        assert_eq!(vertices.counts.shadow.len(), 6);
        let durability = durability_vertices(&view, &player, 854, 480, 1);
        assert_eq!(durability.len(), 18);
    }

    #[test]
    fn cursor_vertices_follow_the_carried_stack() {
        let mut view = DispenserView::from_stacks([None; DISPENSER_SLOT_COUNT]);
        let mut player = Inventory::new();
        player.set_slot(9, Some(stack(264, 2, 0))).unwrap();
        assert!(view.click(&mut player, 9, false, false).unwrap());
        assert_eq!(view.cursor(), Some(stack(264, 2, 0)));
        let (terrain, items, counts) = cursor_vertices(Some(&view), 854, 480, 1, (100.0, 120.0));
        assert!(terrain.is_empty());
        assert_eq!(items.len(), 6);
        assert_eq!(counts.shadow.len(), 6);
        let empty = cursor_vertices(None, 854, 480, 1, (100.0, 120.0));
        assert!(empty.0.is_empty() && empty.1.is_empty());
        assert!(empty.2.shadow.is_empty());
    }
}
