//! Bounded in-memory chest tiles for the viewer.
//!
//! At most [`MAX_CHESTS`] chest compounds are retained, keyed by block
//! position. Nothing is read from or written to the world or a save; a chest is
//! created empty on demand and its contents live only for this process.

use std::{collections::BTreeMap, fmt};

use beta_core::{
    chest_nbt,
    nbt::{Tag, TagType},
};

use crate::chest_view::{ChestView, ChestViewError};

/// Block position of one chest.
pub type ChestPos = [i32; 3];

/// Bound on simultaneously retained chest compounds.
pub const MAX_CHESTS: usize = 8;

/// Reasons a chest cannot be registered, opened or committed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChestRuntimeError {
    /// [`MAX_CHESTS`] non-evictable chests are already retained.
    Capacity,
    /// No chest is registered at the requested position.
    NotRegistered,
    /// The source tile or view is not a valid chest for this position.
    InvalidSource(chest_nbt::ChestError),
}

impl fmt::Display for ChestRuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Capacity => f.write_str("chest runtime capacity reached"),
            Self::NotRegistered => f.write_str("chest position is not registered"),
            Self::InvalidSource(e) => write!(f, "invalid chest source: {e}"),
        }
    }
}

impl std::error::Error for ChestRuntimeError {}

impl From<chest_nbt::ChestError> for ChestRuntimeError {
    fn from(e: chest_nbt::ChestError) -> Self {
        Self::InvalidSource(e)
    }
}

/// One empty native chest tile compound at `pos`.
#[must_use]
pub fn empty_chest(pos: ChestPos) -> Tag {
    Tag::Compound(vec![
        ("id".into(), Tag::String("Chest".into())),
        ("x".into(), Tag::Int(pos[0])),
        ("y".into(), Tag::Int(pos[1])),
        ("z".into(), Tag::Int(pos[2])),
        (
            "Items".into(),
            Tag::List {
                element_type: TagType::End,
                values: Vec::new(),
            },
        ),
    ])
}

/// An all-empty chest can be evicted without losing any item.
fn is_pristine(tag: &Tag) -> bool {
    chest_nbt::read(tag).is_ok_and(|chest| chest.slots.iter().all(Option::is_none))
}

/// Bounded set of in-memory chest compounds keyed by position.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChestRuntime {
    chests: BTreeMap<ChestPos, Tag>,
}

impl ChestRuntime {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register an empty chest at `pos`. Existing entries are kept, so
    /// reopening a chest preserves its items. When the runtime is full, one
    /// pristine (all-empty) chest is evicted; if every retained chest holds an
    /// item the request is rejected without changing the runtime.
    pub fn ensure(&mut self, pos: ChestPos) -> Result<(), ChestRuntimeError> {
        if self.chests.contains_key(&pos) {
            return Ok(());
        }
        if self.chests.len() >= MAX_CHESTS {
            let pristine = self
                .chests
                .iter()
                .find(|(_, tag)| is_pristine(tag))
                .map(|(pos, _)| *pos)
                .ok_or(ChestRuntimeError::Capacity)?;
            self.chests.remove(&pristine);
        }
        self.chests.insert(pos, empty_chest(pos));
        Ok(())
    }

    /// Build a view from a clone of the stored tile; edits stay in the view
    /// until [`Self::commit`].
    pub fn open(&mut self, pos: ChestPos) -> Result<ChestView, ChestRuntimeError> {
        let tag = self
            .chests
            .get(&pos)
            .ok_or(ChestRuntimeError::NotRegistered)?;
        ChestView::open(tag).map_err(|e| match e {
            ChestViewError::Chest(e) => ChestRuntimeError::InvalidSource(e),
            _ => ChestRuntimeError::InvalidSource(chest_nbt::ChestError("invalid chest view")),
        })
    }

    /// Replace the stored tile with the view's current tile. The view must
    /// belong to `pos` and must not hold a cursor, otherwise the runtime is
    /// unchanged.
    pub fn commit(&mut self, pos: ChestPos, view: &ChestView) -> Result<(), ChestRuntimeError> {
        if !self.chests.contains_key(&pos) {
            return Err(ChestRuntimeError::NotRegistered);
        }
        let tile = view
            .close()
            .map_err(|_| ChestRuntimeError::InvalidSource(chest_nbt::ChestError("cursor held")))?;
        let chest = chest_nbt::read(&tile)?;
        if chest.pos != pos {
            return Err(ChestRuntimeError::InvalidSource(chest_nbt::ChestError(
                "changing coordinates unsupported",
            )));
        }
        self.chests.insert(pos, tile);
        Ok(())
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.chests.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.chests.is_empty()
    }
}
