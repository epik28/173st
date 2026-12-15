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

/// `/gui/container.png` UV origin of the upper chest background blit.
pub const UPPER_UV: (u32, u32) = (0, 0);
/// `/gui/container.png` UV origin of the lower chest background blit.
pub const LOWER_UV: (u32, u32) = (0, 126);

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
    closed: bool,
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
            closed: false,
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
        if self.closed {
            return Ok(false);
        }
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
    /// Return the carried cursor stack to the player inventory. The cursor is
    /// cleared only when the whole stack was inserted; a full inventory leaves
    /// the view and the cursor unchanged. Returns whether no cursor remains.
    pub fn return_cursor(&mut self, player: &mut Inventory) -> bool {
        let Some(cursor) = self.session.cursor else {
            return true;
        };
        let mut incoming = Some(cursor);
        if !matches!(player.insert(&mut incoming), Ok(true)) {
            return false;
        }
        self.session.cursor = None;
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
    pub scale: u32,
}
/// Native hp/cd single-chest geometry, in physical pixels. Background uses
/// /gui/container.png: upper 176x71 at UV (0,0), lower 176x96 at UV (0,126).
/// The 168-high panel is centered while only 167 pixels are drawn (native
/// quirk). Slot rectangles are the native 16x16 slot cells; [`hit_test`]
/// applies the native 18x18 click box around them.
pub fn layout(width: u32, height: u32, scale: u32) -> ChestLayout {
    let scale = scale.max(1);
    let s = scale as f32;
    let logical_width = (width / scale) as i32;
    let logical_height = (height / scale) as i32;
    let x = ((logical_width - 176) / 2) as f32 * s;
    let y = ((logical_height - 168) / 2) as f32 * s;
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
        scale,
    }
}
/// Slot under the pointer using the native `[slot - 1, slot + 17)` GUI-pixel
/// box, i.e. the 16x16 slot cell plus a one-GUI-pixel margin on every side,
/// scaled by the integer GUI scale.
pub fn hit_test(layout: &ChestLayout, x: f32, y: f32) -> Option<usize> {
    let margin = layout.scale.max(1) as f32;
    layout.slots.iter().position(|r| {
        x >= r.x - margin
            && x < r.x + r.width + margin
            && y >= r.y - margin
            && y < r.y + r.height + margin
    })
}
