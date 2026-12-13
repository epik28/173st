//! Thin transactional adapter for known sand/gravel neighbor callbacks.
//!
//! Storage and ordering are the accepted core `TickQueue` (`fd.c`/`qy`):
//! three-tick native delay, `(position, block ID)` deduplication and
//! `(due, sequence)` order with the sequence consumed on every call.
//! This adapter does not replace the unified queue in `tick_runtime`;
//! it preserves the older ready/commit contract used by the captured
//! `sand_schedule_world` fixture: due events are *peeked* by [`Self::ready`]
//! and removed only by an explicit [`Self::commit`] after the caller's
//! world transition succeeded (unknown or failed edits can be retried).
//! The production pump in `tick_runtime` instead consumes the same core
//! queue destructively, removing each entry before its callback exactly
//! like native `fd.a(Z)`.
//!
//! Bounds to note: pending entries are capped by the core queue
//! (`MAX_PENDING = 1005`) instead of the former adapter-local 4096, and the
//! adapter still refuses a schedule whose due time overflows `i64`
//! (the core queue itself wraps like a Java `long`; the adapter keeps its
//! captured-fixture overflow error for this sand-only surface).

use beta_core::sand_fall;
use beta_core::tick_queue::{
    QueueError, QueueSnapshot, ScheduleContext, ScheduleOutcome, TickQueue,
};

pub type Position = (i32, i32, i32);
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
    queue: TickQueue,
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
        let delay = i32::from(sand_fall::native_schedule_delay());
        now.checked_add(i64::from(delay))
            .ok_or(ScheduleError::ClockOverflow)?;
        // The core queue wraps its i64 sequence like Java; refuse to hand
        // out a sequence this adapter could not represent as `u64`.
        if self.queue.next_sequence() < 0 || self.queue.next_sequence() == i64::MAX {
            return Err(ScheduleError::SequenceOverflow);
        }
        let outcome = self
            .queue
            .schedule(
                position.0,
                position.1,
                position.2,
                block,
                delay,
                ScheduleContext::new(now, available, false, block),
            )
            .map_err(|error| match error {
                QueueError::Full => ScheduleError::QueueFull,
                // ScheduleContext above is never remote, so the core queue
                // cannot fail for any other reason on this path.
                _ => ScheduleError::QueueFull,
            })?;
        Ok(matches!(outcome, ScheduleOutcome::Queued))
    }

    /// Snapshot the events due at the beginning of this pass, preserving the
    /// native 1000-event pass limit and insertion order for equal due times.
    /// Nothing is removed; call [`Self::commit`] per processed event.
    #[must_use]
    pub fn ready(&self, now: i64) -> Vec<Scheduled> {
        self.queue
            .entries()
            .filter(|tick| tick.due <= now)
            .take(MAX_NATIVE_PER_PASS)
            .map(|tick| Scheduled {
                due: tick.due,
                sequence: u64::try_from(tick.sequence).unwrap_or(u64::MAX),
                position: (tick.x, tick.y, tick.z),
                block: tick.id,
            })
            .collect()
    }

    /// Remove a processed or explicitly discarded event only after its world
    /// transaction has succeeded. Do not commit on unknown or failed edits.
    pub fn commit(&mut self, entry: Scheduled) -> Result<(), ScheduleError> {
        let snapshot = self.queue.snapshot();
        let Some(index) = snapshot.entries.iter().position(|tick| {
            tick.due == entry.due
                && (tick.x, tick.y, tick.z) == entry.position
                && tick.id == entry.block
                && u64::try_from(tick.sequence).unwrap_or(u64::MAX) == entry.sequence
        }) else {
            return Err(ScheduleError::UnknownEvent);
        };
        let mut entries = snapshot.entries;
        entries.remove(index);
        // Removing one entry from a valid snapshot keeps every core
        // invariant (strict order, unique sequence/identity, and
        // `next_sequence` above all remaining sequences), so restore
        // cannot fail; map any surprise to UnknownEvent without mutating.
        let restored = QueueSnapshot {
            next_sequence: snapshot.next_sequence,
            entries,
        };
        self.queue
            .restore(&restored)
            .map_err(|_| ScheduleError::UnknownEvent)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
}
