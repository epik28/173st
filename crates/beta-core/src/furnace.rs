//! Pure Beta 1.7.3 furnace (`sk`) state machine.
//!
//! This is a direct model of the pinned client bytecode `sk.n_()`, `sk.l()`,
//! `sk.k()`, `sk.a(iz)` and `sk.d()`: burn/cook timers, fuel consumption,
//! smelting and the ordered world events emitted by a tick. It performs no
//! world, GUI or NBT I/O; persistence and rendering stay with the caller.
//!
//! The native smelting and fuel tables come from the frozen
//! `tests/fixtures/furnace/registry.tsv` capture and are checked against it by
//! `tests/furnace_fixture.rs`.

use std::{error::Error, fmt};

use crate::items::{ItemKind, ItemStack};

/// Native furnace slots: input, fuel, output (`sk.i`).
pub const FURNACE_SLOT_COUNT: usize = 3;
/// Ticks needed to finish one smelt (`sk.n_()` compares `cookTime` with 200).
pub const COOK_TICKS: i32 = 200;
/// Native output stack check `slot2.count < sk.d()`; `sk.d()` returns 64.
pub const OUTPUT_STACK_LIMIT: i32 = 64;
/// Largest non-negative persisted timer. Beta stores `BurnTime`/`CookTime` as
/// NBT shorts, so the reachable non-negative domain is `i16::MAX`.
pub const MAX_TIMER: i32 = i16::MAX as i32;
/// A valid cook progress after any tick is in `0..=199`; 200 resets to zero.
pub const MAX_COOK_TIME: i32 = COOK_TICKS - 1;
/// Largest non-negative item damage. `iz.d` is an int, but persisted item
/// damage is an NBT short; the frozen corpus only needs `0` and `1`.
pub const MAX_STACK_DAMAGE: u16 = i16::MAX as u16;
/// Native maximum stack size in Beta 1.7.3; used only for IDs the verified
/// item registry does not know yet but the furnace registry proves exist.
pub const MAX_NATIVE_STACK: u8 = 64;

/// One native `iz` stack in a furnace slot.
///
/// `items::ItemStack` cannot represent every native furnace stack: the frozen
/// corpus contains the output stack `265,1,1`, but iron ingots are not durable
/// and `ItemStack` rejects damage on them. It also lacks two IDs that the
/// native furnace registry does contain (glass `20` as a recipe result and
/// cactus `81` as a recipe input). This type accepts exactly the IDs proved by
/// the item registry or present in the frozen furnace registry, applies the
/// known per-item stack limit where available, and bounds damage explicitly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FurnaceStack {
    id: u16,
    count: u8,
    damage: u16,
}

impl FurnaceStack {
    pub fn new(id: u16, count: u8, damage: u16) -> Result<Self, FurnaceError> {
        if !is_supported_id(id) {
            return Err(FurnaceError::UnsupportedItem(id));
        }
        if damage > MAX_STACK_DAMAGE {
            return Err(FurnaceError::UnsupportedDamage(damage));
        }
        let max = stack_limit(id);
        if count == 0 || count > max {
            return Err(FurnaceError::InvalidCount { count, max });
        }
        Ok(Self { id, count, damage })
    }

    /// Convert an inventory stack; always valid because it already is one.
    pub fn from_item_stack(stack: ItemStack) -> Self {
        Self {
            id: stack.id(),
            count: stack.count(),
            damage: stack.damage(),
        }
    }

    /// Inventory representation when the damage value is one `ItemStack`
    /// supports; `None` for native-only variants such as `265,1,1`.
    pub fn to_item_stack(self) -> Option<ItemStack> {
        ItemStack::new(self.id, self.count, self.damage).ok()
    }

    pub const fn id(self) -> u16 {
        self.id
    }

    pub const fn count(self) -> u8 {
        self.count
    }

    pub const fn damage(self) -> u16 {
        self.damage
    }

    pub fn max_stack(self) -> u8 {
        stack_limit(self.id)
    }

    /// Native `iz.a(iz)`: same item ID and same damage.
    pub const fn same_item_and_damage(self, other: Self) -> bool {
        self.id == other.id && self.damage == other.damage
    }
}

/// IDs proved by the verified item registry, or present in the frozen native
/// furnace registry as an input, result or fuel.
fn is_supported_id(id: u16) -> bool {
    ItemKind::from_native_id(id).is_ok()
        || SMELTING
            .iter()
            .any(|&(input, result, ..)| input == id || result == id)
        || FUEL_TICKS.iter().any(|&(fuel, _)| fuel == id)
}

fn stack_limit(id: u16) -> u8 {
    ItemKind::from_native_id(id).map_or(MAX_NATIVE_STACK, |kind| kind.max_stack())
}

impl From<ItemStack> for FurnaceStack {
    fn from(stack: ItemStack) -> Self {
        Self::from_item_stack(stack)
    }
}

/// Rejected furnace stack or timer value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FurnaceError {
    UnsupportedItem(u16),
    UnsupportedDamage(u16),
    InvalidCount {
        count: u8,
        max: u8,
    },
    InvalidTimer {
        field: &'static str,
        value: i32,
        max: i32,
    },
}

impl fmt::Display for FurnaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedItem(id) => {
                write!(f, "item ID {id} is outside the verified furnace set")
            }
            Self::UnsupportedDamage(damage) => {
                write!(
                    f,
                    "furnace stack damage {damage} exceeds {MAX_STACK_DAMAGE}"
                )
            }
            Self::InvalidCount { count, max } => {
                write!(
                    f,
                    "furnace stack count {count} is invalid for maximum {max}"
                )
            }
            Self::InvalidTimer { field, value, max } => {
                write!(f, "furnace {field} {value} is outside 0..={max}")
            }
        }
    }
}

impl Error for FurnaceError {}

/// World facts a furnace tick can observe; only the native `fd.B` remote flag
/// changes behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FurnaceWorld {
    pub remote: bool,
}

/// Ordered furnace side effects of one tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FurnaceEvent {
    /// Native `tc.a(lit, world, x, y, z)` block-state change.
    Lit(bool),
    /// Native `ow.y_()` dirty marker.
    MarkDirty,
}

/// Fully validated furnace state and the result of one tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FurnaceState {
    slots: [Option<FurnaceStack>; FURNACE_SLOT_COUNT],
    burn_time: i32,
    current_item_burn_time: i32,
    cook_time: i32,
}

impl FurnaceState {
    /// Build a state with explicit limits: timers non-negative and bounded by
    /// [`MAX_TIMER`], cook progress by [`MAX_COOK_TIME`]. Invalid input is
    /// rejected without constructing a partially valid state.
    pub fn new(
        slots: [Option<FurnaceStack>; FURNACE_SLOT_COUNT],
        burn_time: i32,
        current_item_burn_time: i32,
        cook_time: i32,
    ) -> Result<Self, FurnaceError> {
        let state = Self {
            slots,
            burn_time,
            current_item_burn_time,
            cook_time,
        };
        state.validate()?;
        Ok(state)
    }

    fn validate(&self) -> Result<(), FurnaceError> {
        validate_timer("burn_time", self.burn_time, MAX_TIMER)?;
        validate_timer(
            "current_item_burn_time",
            self.current_item_burn_time,
            MAX_TIMER,
        )?;
        validate_timer("cook_time", self.cook_time, MAX_COOK_TIME)
    }

    pub const fn slots(&self) -> &[Option<FurnaceStack>; FURNACE_SLOT_COUNT] {
        &self.slots
    }

    pub fn slot(&self, index: usize) -> Option<FurnaceStack> {
        self.slots.get(index).copied().flatten()
    }

    pub const fn burn_time(&self) -> i32 {
        self.burn_time
    }

    pub const fn current_item_burn_time(&self) -> i32 {
        self.current_item_burn_time
    }

    pub const fn cook_time(&self) -> i32 {
        self.cook_time
    }

    /// Native `sk.b()`: `burnTime > 0`.
    pub const fn is_burning(&self) -> bool {
        self.burn_time > 0
    }
}

fn validate_timer(field: &'static str, value: i32, max: i32) -> Result<(), FurnaceError> {
    if !(0..=max).contains(&value) {
        return Err(FurnaceError::InvalidTimer { field, value, max });
    }
    Ok(())
}

/// Result of a tick: the updated state plus its ordered events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FurnaceTick {
    pub state: FurnaceState,
    pub events: Vec<FurnaceEvent>,
}

/// Native `sk.n_()` for one tick. The state must be valid by construction
/// ([`FurnaceState::new`]); no arithmetic can overflow within the limits.
pub fn tick(state: &mut FurnaceState, world: FurnaceWorld) -> FurnaceTick {
    let was_burning = state.burn_time > 0;
    let mut changed = false;
    let mut events = Vec::new();
    if state.burn_time > 0 {
        state.burn_time -= 1;
    }
    if !world.remote {
        if state.burn_time == 0 && can_smelt(state) {
            state.current_item_burn_time = fuel_ticks(state.slots[1]);
            state.burn_time = state.current_item_burn_time;
            if state.burn_time > 0 {
                changed = true;
                if let Some(fuel) = state.slots[1].as_mut() {
                    fuel.count -= 1;
                    if fuel.count == 0 {
                        state.slots[1] = None;
                    }
                }
            }
        }
        if state.burn_time > 0 && can_smelt(state) {
            state.cook_time += 1;
            if state.cook_time == COOK_TICKS {
                state.cook_time = 0;
                smelt_item(state);
                changed = true;
            }
        } else {
            state.cook_time = 0;
        }
        if was_burning != (state.burn_time > 0) {
            changed = true;
            events.push(FurnaceEvent::Lit(state.burn_time > 0));
        }
        if changed {
            events.push(FurnaceEvent::MarkDirty);
        }
    }
    FurnaceTick {
        state: state.clone(),
        events,
    }
}

/// Native `sk.l()`: whether the current input can be smelted into the output.
pub fn can_smelt(state: &FurnaceState) -> bool {
    let Some(input) = state.slots[0] else {
        return false;
    };
    let Some(recipe) = smelting_result(input.id()) else {
        return false;
    };
    let Some(output) = state.slots[2] else {
        return true;
    };
    if !output.same_item_and_damage(recipe) {
        return false;
    }
    if i32::from(output.count) < OUTPUT_STACK_LIMIT
        && i32::from(output.count) < i32::from(output.max_stack())
    {
        return true;
    }
    i32::from(output.count) < i32::from(recipe.count)
}

/// Native `sk.k()`: deposit one smelted item, re-checking `can_smelt` first.
fn smelt_item(state: &mut FurnaceState) {
    if !can_smelt(state) {
        return;
    }
    let Some(input) = state.slots[0] else {
        return;
    };
    let Some(recipe) = smelting_result(input.id()) else {
        return;
    };
    match state.slots[2].as_mut() {
        None => state.slots[2] = Some(recipe),
        Some(output) => {
            // Native compares `iz.c` (item ID); can_smelt already proved both
            // ID and damage match, so this mirrors the bytecode branch.
            if output.id() == recipe.id() {
                output.count += 1;
            }
        }
    }
    if let Some(input) = state.slots[0].as_mut() {
        input.count -= 1;
        if input.count == 0 {
            state.slots[0] = None;
        }
    }
}

/// Native `sk.a(iz)`: burn ticks of a fuel stack.
pub fn fuel_ticks(stack: Option<FurnaceStack>) -> i32 {
    let Some(stack) = stack else {
        return 0;
    };
    FUEL_TICKS
        .iter()
        .find(|(id, _)| *id == stack.id())
        .map_or(0, |&(_, ticks)| ticks)
}

/// Native smelting result for an input item ID, or `None` when no recipe
/// exists. Exactly the rows of the frozen `registry.tsv`.
pub fn smelting_result(input_id: u16) -> Option<FurnaceStack> {
    SMELTING
        .iter()
        .find(|(id, ..)| *id == input_id)
        .and_then(|&(_, id, count, damage)| FurnaceStack::new(id, count, damage).ok())
}

/// Native `ey.a().b()` smelting map: input ID -> exact result stack.
const SMELTING: &[(u16, u16, u8, u16)] = &[
    (4, 1, 1, 0),
    (12, 20, 1, 0),
    (14, 266, 1, 0),
    (15, 265, 1, 0),
    (17, 263, 1, 1),
    (56, 264, 1, 0),
    (81, 351, 1, 2),
    (319, 320, 1, 0),
    (337, 336, 1, 0),
    (349, 350, 1, 0),
];

/// Native fuel values probed for every existing item ID by the C01 oracle.
const FUEL_TICKS: &[(u16, i32)] = &[
    (5, 300),
    (6, 100),
    (17, 300),
    (25, 300),
    (47, 300),
    (53, 300),
    (54, 300),
    (58, 300),
    (63, 300),
    (64, 300),
    (68, 300),
    (72, 300),
    (84, 300),
    (85, 300),
    (95, 300),
    (96, 300),
    (263, 1600),
    (280, 100),
    (327, 20000),
];
