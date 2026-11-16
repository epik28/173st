//! Bounded, transactional scheduler for known sand/gravel neighbor callbacks.
//!
//! Scheduling matches the tested native three-tick delay, (position, block ID)
//! deduplication and FIFO ties. This is not a general native world scheduler:
//! no immediate-tick mode, persistence, or automatic physics/notifications.
//! Due events remain queued until explicitly committed so an integration can
//! reject an unsupported world transition without losing its event.
use std::collections::BTreeSet;

pub type Position = (i32, i32, i32);
const MAX_PENDING: usize = 4096;
const MAX_NATIVE_PER_PASS: usize = 1000;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Scheduled {
    pub due: i64,
    sequence: u64,
    pub position: Position,
    pub block: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScheduleError {
    UnsupportedBlock,
    InvalidPosition,
    QueueFull,
    ClockOverflow,
    SequenceOverflow,
    UnknownEvent,
}

#[derive(Clone, Debug, Default)]
pub struct SandScheduler {
    entries: BTreeSet<Scheduled>,
    identities: BTreeSet<(Position, u8)>,
    next_sequence: u64,
}

impl SandScheduler {
    /// Register a known block-placement or neighbor callback. The caller must
    /// perform the native ±8 availability check before passing `available`.
    /// Returns false for an unavailable neighborhood or an existing event.
    pub fn schedule(
        &mut self,
        now: i64,
        position: Position,
        block: u8,
        available: bool,
    ) -> Result<bool, ScheduleError> {
        if !matches!(block, 12 | 13) {
            return Err(ScheduleError::UnsupportedBlock);
        }
        if !(0..128).contains(&position.1) {
            return Err(ScheduleError::InvalidPosition);
        }
        if !available || self.identities.contains(&(position, block)) {
            return Ok(false);
        }
        if self.entries.len() >= MAX_PENDING {
            return Err(ScheduleError::QueueFull);
        }
        let due = now
            .checked_add(i64::from(beta_core::sand_fall::native_schedule_delay()))
            .ok_or(ScheduleError::ClockOverflow)?;
        let next = self
            .next_sequence
            .checked_add(1)
            .ok_or(ScheduleError::SequenceOverflow)?;
        let entry = Scheduled {
            due,
            sequence: self.next_sequence,
            position,
            block,
        };
        self.entries.insert(entry);
        self.identities.insert((position, block));
        self.next_sequence = next;
        Ok(true)
    }

    /// Snapshot the events due at the beginning of this pass, preserving the
    /// native 1000-event pass limit and insertion order for equal due times.
    #[must_use]
    pub fn ready(&self, now: i64) -> Vec<Scheduled> {
        self.entries
            .iter()
            .take_while(|e| e.due <= now)
            .take(MAX_NATIVE_PER_PASS)
            .copied()
            .collect()
    }

    /// Remove a processed or explicitly discarded event only after its world
    /// transaction has succeeded. Do not commit on unknown or failed edits.
    pub fn commit(&mut self, entry: Scheduled) -> Result<(), ScheduleError> {
        if !self.entries.remove(&entry) {
            return Err(ScheduleError::UnknownEvent);
        }
        self.identities.remove(&(entry.position, entry.block));
        Ok(())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
