//! Isolated viewer-facing state and layout for a single Beta chest.
//!
//! No world I/O or renderer integration. Caller must have complete ownership
//! of the player inventory/cursor and must reject unsupported player item NBT;
//! this adapter guards only chest tile/item extensions. `close` refuses a held
//! cursor instead of implementing native drop-on-close. Never persist this
//! partial state as a complete world save.
use beta_core::{
    chest_nbt::{self, Chest},
    chest_session::ChestSession,
    chest_transfer::ChestContainer,
    items::{Inventory, ItemStack},
    nbt::Tag,
};
use std::fmt;
#[derive(Debug)]
pub enum ChestViewError {
    Chest(chest_nbt::ChestError),
    CursorHeld,
    ShiftWhileHolding,
}
impl fmt::Display for ChestViewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Chest(e) => write!(f, "chest: {e}"),
            Self::CursorHeld => f.write_str("cursor must be empty before closing"),
            Self::ShiftWhileHolding => {
                f.write_str("shift click while holding an item is unsupported")
            }
        }
    }
}
impl std::error::Error for ChestViewError {}
impl From<chest_nbt::ChestError> for ChestViewError {
    fn from(e: chest_nbt::ChestError) -> Self {
        Self::Chest(e)
    }
}
#[derive(Debug, Clone)]
pub struct ChestView {
    source: Tag,
    session: ChestSession,
    pos: [i32; 3],
}
impl ChestView {
    /// Starts with an empty cursor. Caller must reject an existing cursor item.
    pub fn open(tile: &Tag) -> Result<Self, ChestViewError> {
        let chest = chest_nbt::read(tile)?;
        Ok(Self {
            source: tile.clone(),
            session: ChestSession {
                chest: chest.slots,
                cursor: None,
            },
            pos: chest.pos,
        })
    }
    pub fn chest(&self) -> &[Option<ItemStack>; 27] {
        &self.session.chest
    }
    pub fn cursor(&self) -> Option<ItemStack> {
        self.session.cursor
    }
    pub fn tile(&self) -> &Tag {
        &self.source
    }
    /// All edits are transactional: failed extension validation leaves both
    /// the chest view and player inventory unchanged.
    pub fn click(
        &mut self,
        player: &mut Inventory,
        index: usize,
        right: bool,
        shift: bool,
    ) -> Result<bool, ChestViewError> {
        let mut next_player = player.clone();
        let mut next_session = self.session.clone();
        let changed = if shift {
            if next_session.cursor.is_some() {
                return Err(ChestViewError::ShiftWhileHolding);
            }
            let mut container = ChestContainer {
                chest: next_session.chest,
                player: *next_player.slots(),
            };
            let changed = container.shift_click(index);
            if changed {
                next_session.chest = container.chest;
                for (slot, stack) in container.player.into_iter().enumerate() {
                    next_player.set_slot(slot, stack).expect("valid slot");
                }
            }
            changed
        } else {
            next_session.click(&mut next_player, index, right)
        };
        if !changed {
            return Ok(false);
        }
        let next_tag = chest_nbt::with_items(
            &self.source,
            &Chest {
                pos: self.pos,
                slots: next_session.chest,
            },
        )?;
        self.source = next_tag;
        self.session = next_session;
        *player = next_player;
        Ok(true)
    }
    /// Return the modified tile only if there is no cursor item to lose.
    pub fn close(&self) -> Result<Tag, ChestViewError> {
        if self.session.cursor.is_some() {
            return Err(ChestViewError::CursorHeld);
        }
        Ok(self.source.clone())
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}
#[derive(Debug, Clone, PartialEq)]
pub struct ChestLayout {
    pub panel: Rect,
    pub upper: Rect,
    pub lower: Rect,
    pub slots: [Rect; 63],
}
/// Native hp/cd single-chest geometry, in physical pixels. Background uses
/// /gui/container.png: upper 176x71 at (0,0), lower 176x96 at (0,126).
pub fn layout(width: u32, height: u32, scale: u32) -> ChestLayout {
    let scale = scale.max(1);
    let s = scale as f32;
    let x = (width.div_ceil(scale) as i32 / 2 - 88) as f32 * s;
    let y = (height.div_ceil(scale) as i32 / 2 - 84) as f32 * s;
    let rect = |x, y, w, h| Rect {
        x,
        y,
        width: w,
        height: h,
    };
    let slots = std::array::from_fn(|i| {
        let (column, row_y) = if i < 27 {
            (i % 9, 18 + (i / 9) * 18)
        } else if i < 54 {
            ((i - 27) % 9, 85 + ((i - 27) / 9) * 18)
        } else {
            (i - 54, 143)
        };
        rect(
            x + (8 + column * 18) as f32 * s,
            y + row_y as f32 * s,
            16.0 * s,
            16.0 * s,
        )
    });
    ChestLayout {
        panel: rect(x, y, 176.0 * s, 168.0 * s),
        upper: rect(x, y, 176.0 * s, 71.0 * s),
        lower: rect(x, y + 71.0 * s, 176.0 * s, 96.0 * s),
        slots,
    }
}
pub fn hit_test(layout: &ChestLayout, x: f32, y: f32) -> Option<usize> {
    layout
        .slots
        .iter()
        .position(|r| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height)
}
