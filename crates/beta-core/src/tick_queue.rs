//! Native scheduled-block-tick queue for Beta 1.7.3 `fd.c(IIIII)` / `fd.a(Z)`.
//!
//! The original `fd` keeps a `TreeSet E` ordered by `qy.compareTo` (absolute
//! due time, then the global sequence number) and a `HashSet F` keyed by
//! `(x, y, z, block id)`. Every `fd.c` call constructs a fresh `qy` first and
//! therefore consumes one sequence number even when the tick is rejected as a
//! duplicate, lies outside the loaded area, or takes the remote immediate path.
//! `fd.a(Z)` removes an entry from both sets *before* running its callback and
//! processes at most `min(E.size(), 1000)` entries per call.
//!
//! This module models those two structures, their native insertion rules and
//! the project save-format snapshot. The world itself (chunk availability,
//! block storage and the callback registry) stays with the caller.
//!
//! The native queue is unbounded; this bounded implementation documents
//! [`MAX_PENDING`] and reports overflow as [`QueueError::Full`] instead of
//! silently dropping a tick.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

/// Maximum number of pending entries this queue accepts.
///
/// The frozen TICKS-001-C01 corpus bounds a scene at 1005 pending entries; the
/// queue refuses to grow past that documented bound instead of losing ticks.
pub const MAX_PENDING: usize = 1005;

/// Native per-pass limit of `fd.a(Z)` (`min(E.size(), 1000)` is taken once).
pub const MAX_NATIVE_PER_PASS: usize = 1000;

/// Identity of a scheduled tick: `qy.equals`/`hashCode` use exactly these four
/// fields, so due time and sequence number are ignored for de-duplication.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TickIdentity {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub id: u8,
}

impl TickIdentity {
    #[must_use]
    pub const fn new(x: i32, y: i32, z: i32, id: u8) -> Self {
        Self { x, y, z, id }
    }
}

/// One `qy` entry. `due` is the absolute world time and `sequence` the value of
/// the global `qy.f` counter at construction; both are Java `long`s.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScheduledTick {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub id: u8,
    pub due: i64,
    pub sequence: i64,
}

impl ScheduledTick {
    #[must_use]
    pub const fn new(x: i32, y: i32, z: i32, id: u8, due: i64, sequence: i64) -> Self {
        Self {
            x,
            y,
            z,
            id,
            due,
            sequence,
        }
    }

    #[must_use]
    pub const fn identity(&self) -> TickIdentity {
        TickIdentity::new(self.x, self.y, self.z, self.id)
    }

    /// Native `TreeSet` ordering key: due time, then sequence number.
    #[must_use]
    pub const fn order_key(&self) -> (i64, i64) {
        (self.due, self.sequence)
    }
}

/// World-side inputs of one native `fd.c(IIIII)` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScheduleContext {
    pub world_time: i64,
    /// Result of the native ±8 area check around the position.
    pub area_loaded: bool,
    /// Native `fd.a` flag: remote worlds run the callback immediately.
    pub remote: bool,
    /// Block id at the position, read by the caller only when native reads it.
    pub world_block: u8,
}

impl ScheduleContext {
    #[must_use]
    pub const fn new(world_time: i64, area_loaded: bool, remote: bool, world_block: u8) -> Self {
        Self {
            world_time,
            area_loaded,
            remote,
            world_block,
        }
    }
}

/// Result of one native `fd.c(IIIII)` call. The sequence number is consumed in
/// every variant, matching `new qy(...)` at the start of the native method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleOutcome {
    /// Added to both `E` and `F`.
    Queued,
    /// The identity was already pending; due time and sequence are unchanged.
    Duplicate,
    /// The ±8 area is not loaded; nothing was queued.
    Unloaded,
    /// Remote world: the callback must run immediately instead of queueing.
    RemoteCallback(ScheduledTick),
    /// Remote world: block mismatch, zero id or unloaded area; nothing queued.
    RemoteSkipped,
}

/// Result of a bounded `fd.a(Z)` pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PumpOutcome {
    /// Number of entries removed and handed to the callback.
    pub processed: usize,
    /// Native return value `!E.isEmpty()`.
    pub remaining: bool,
}

/// Errors from the bounded queue and its snapshots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueError {
    /// [`MAX_PENDING`] pending entries are already stored.
    Full,
    /// The internal `E`/`F` pair disagrees.
    Invariant(&'static str),
    /// A snapshot breaks the documented invariants.
    InvalidSnapshot(&'static str),
    /// A byte encoding is malformed.
    InvalidEncoding(&'static str),
    /// The snapshot schema version is unknown.
    UnsupportedVersion(u32),
}

impl fmt::Display for QueueError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Full => write!(formatter, "scheduled tick queue is full ({MAX_PENDING})"),
            Self::Invariant(reason) => write!(formatter, "scheduled tick invariant: {reason}"),
            Self::InvalidSnapshot(reason) => write!(formatter, "invalid tick snapshot: {reason}"),
            Self::InvalidEncoding(reason) => write!(formatter, "invalid tick encoding: {reason}"),
            Self::UnsupportedVersion(version) => {
                write!(formatter, "unsupported tick snapshot version {version}")
            }
        }
    }
}

impl Error for QueueError {}

/// Native `E`/`F` pair plus the global `qy.f` sequence counter.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TickQueue {
    /// `E`: ordered by `(due, sequence)`; the key is that native order.
    entries: OrderedEntries,
    /// `F`: identity to the matching `E` key.
    identities: IdentityIndex,
    next_sequence: i64,
}

impl TickQueue {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
            identities: BTreeMap::new(),
            next_sequence: 0,
        }
    }

    /// Current value of `qy.f`, i.e. the sequence the next `fd.c` will use.
    #[must_use]
    pub const fn next_sequence(&self) -> i64 {
        self.next_sequence
    }

    /// `E.size()`.
    #[must_use]
    pub fn pending(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Pending entries in native `TreeSet` order.
    pub fn entries(&self) -> impl Iterator<Item = &ScheduledTick> {
        self.entries.values()
    }

    /// Pending identities in deterministic sorted order (`F` is a `HashSet`).
    pub fn identities(&self) -> impl Iterator<Item = TickIdentity> + '_ {
        self.identities.keys().copied()
    }

    #[must_use]
    pub fn contains(&self, identity: TickIdentity) -> bool {
        self.identities.contains_key(&identity)
    }

    /// One native `fd.c(IIIII)` call for a non-remote read of the world.
    ///
    /// `context.area_loaded` is the result of the native ±8 check around the
    /// position and `context.world_block` the block id at the position. The
    /// sequence number is consumed on every call, including failures;
    /// `world_time + delay` wraps like a Java `long`.
    pub fn schedule(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        id: u8,
        delay: i32,
        context: ScheduleContext,
    ) -> Result<ScheduleOutcome, QueueError> {
        let ScheduleContext {
            world_time,
            area_loaded,
            remote,
            world_block,
        } = context;
        let identity = TickIdentity::new(x, y, z, id);
        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.wrapping_add(1);
        if remote {
            if area_loaded && world_block == id && id > 0 {
                return Ok(ScheduleOutcome::RemoteCallback(ScheduledTick::new(
                    x, y, z, id, 0, sequence,
                )));
            }
            return Ok(ScheduleOutcome::RemoteSkipped);
        }
        if !area_loaded {
            return Ok(ScheduleOutcome::Unloaded);
        }
        // The native due-time branch is gated by `id > 0`, not by `delay > 0`.
        let due = if id > 0 {
            world_time.wrapping_add(i64::from(delay))
        } else {
            0
        };
        if self.identities.contains_key(&identity) {
            return Ok(ScheduleOutcome::Duplicate);
        }
        if self.entries.len() >= MAX_PENDING {
            return Err(QueueError::Full);
        }
        let tick = ScheduledTick::new(x, y, z, id, due, sequence);
        self.entries.insert(tick.order_key(), tick);
        self.identities.insert(identity, tick.order_key());
        Ok(ScheduleOutcome::Queued)
    }

    /// Remove and return the first entry of `E` if it is due (or `force`).
    ///
    /// Both `E` and `F` are updated before the caller sees the tick, exactly
    /// like the native loop that removes the entry before invoking its
    /// callback.
    pub fn pop_due(&mut self, world_time: i64, force: bool) -> Option<ScheduledTick> {
        let tick = *self.entries.first_key_value()?.1;
        if !force && tick.due > world_time {
            return None;
        }
        self.entries.remove(&tick.order_key());
        self.identities.remove(&tick.identity());
        Some(tick)
    }

    /// One bounded native `fd.a(Z)` pass.
    ///
    /// At most `min(E.size(), 1000)` entries are processed; the limit is taken
    /// once, so entries scheduled by a callback run in the next pass. Entries
    /// are removed before `execute` is called. Returning an error from
    /// `execute` stops the pass and propagates the error.
    pub fn pump<E>(
        &mut self,
        world_time: i64,
        force: bool,
        mut execute: impl FnMut(&mut Self, ScheduledTick) -> Result<(), E>,
    ) -> Result<PumpOutcome, E> {
        let limit = self.entries.len().min(MAX_NATIVE_PER_PASS);
        let mut processed = 0;
        for _ in 0..limit {
            let Some(tick) = self.pop_due(world_time, force) else {
                break;
            };
            processed += 1;
            execute(self, tick)?;
        }
        Ok(PumpOutcome {
            processed,
            remaining: !self.entries.is_empty(),
        })
    }

    /// Check the native `E.size() == F.size()` invariant and both directions of
    /// the identity mapping.
    pub fn check_invariant(&self) -> Result<(), QueueError> {
        if self.entries.len() != self.identities.len() {
            return Err(QueueError::Invariant("E and F sizes differ"));
        }
        for (key, tick) in &self.entries {
            if self.identities.get(&tick.identity()) != Some(key) {
                return Err(QueueError::Invariant("E entry missing from F"));
            }
        }
        for (identity, key) in &self.identities {
            if self.entries.get(key).map(ScheduledTick::identity) != Some(*identity) {
                return Err(QueueError::Invariant("F entry missing from E"));
            }
        }
        Ok(())
    }

    /// Deterministic queue snapshot (`qy.f` and `E` in native order).
    #[must_use]
    pub fn snapshot(&self) -> QueueSnapshot {
        QueueSnapshot {
            next_sequence: self.next_sequence,
            entries: self.entries.values().copied().collect(),
        }
    }

    /// Replace this queue from a snapshot. Nothing changes on error.
    pub fn restore(&mut self, snapshot: &QueueSnapshot) -> Result<(), QueueError> {
        let (entries, identities) = build_maps(snapshot.next_sequence, &snapshot.entries)?;
        self.entries = entries;
        self.identities = identities;
        self.next_sequence = snapshot.next_sequence;
        Ok(())
    }

    /// Versioned ASCII encoding of [`Self::snapshot`].
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        self.snapshot().encode()
    }

    /// Strict inverse of [`Self::encode`].
    pub fn decode(bytes: &[u8]) -> Result<Self, QueueError> {
        let snapshot = QueueSnapshot::decode(bytes)?;
        let mut queue = Self::new();
        queue.restore(&snapshot)?;
        Ok(queue)
    }
}

/// Deterministic snapshot of the native `qy.f` counter and `E` contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueSnapshot {
    pub next_sequence: i64,
    pub entries: Vec<ScheduledTick>,
}

impl QueueSnapshot {
    pub const MAGIC: &'static str = "TICKS_QUEUE";

    /// Versioned ASCII encoding; decoding and re-encoding is byte-identical.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut text = format!("{} 1\nnext_sequence {}\n", Self::MAGIC, self.next_sequence);
        for tick in &self.entries {
            text.push_str(&format!(
                "{} {} {} {} {} {}\n",
                tick.due, tick.sequence, tick.x, tick.y, tick.z, tick.id
            ));
        }
        text.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, QueueError> {
        let text = std::str::from_utf8(bytes)
            .map_err(|_| QueueError::InvalidEncoding("not UTF-8/ASCII"))?;
        let mut lines: Vec<&str> = text.split('\n').collect();
        if lines.last() == Some(&"") {
            lines.pop();
        }
        let mut lines = lines.into_iter();
        if lines.next() != Some("TICKS_QUEUE 1") {
            return Err(QueueError::InvalidEncoding("missing queue header"));
        }
        let next = lines
            .next()
            .ok_or(QueueError::InvalidEncoding("missing next_sequence"))?;
        let next_sequence = next
            .strip_prefix("next_sequence ")
            .ok_or(QueueError::InvalidEncoding("missing next_sequence"))?
            .parse::<i64>()
            .map_err(|_| QueueError::InvalidEncoding("malformed next_sequence"))?;
        let mut entries = Vec::new();
        for line in lines {
            let fields: Vec<&str> = line.split(' ').collect();
            if fields.len() != 6 {
                return Err(QueueError::InvalidEncoding("malformed entry"));
            }
            let mut values = [0_i64; 6];
            for (slot, field) in values.iter_mut().zip(fields) {
                *slot = field
                    .parse()
                    .map_err(|_| QueueError::InvalidEncoding("malformed entry field"))?;
            }
            let id = u8::try_from(values[5])
                .map_err(|_| QueueError::InvalidEncoding("block id outside byte range"))?;
            entries.push(ScheduledTick::new(
                i32::try_from(values[2])
                    .map_err(|_| QueueError::InvalidEncoding("x outside i32"))?,
                i32::try_from(values[3])
                    .map_err(|_| QueueError::InvalidEncoding("y outside i32"))?,
                i32::try_from(values[4])
                    .map_err(|_| QueueError::InvalidEncoding("z outside i32"))?,
                id,
                values[0],
                values[1],
            ));
        }
        let snapshot = Self {
            next_sequence,
            entries,
        };
        validate_snapshot(next_sequence, &snapshot.entries)?;
        Ok(snapshot)
    }
}

/// Combined versioned tick state for the project save format.
///
/// This is not a native snapshot: the Beta client never serialises `fd.E/F`.
/// It binds the scheduled queue to the world clock and the random-tick state so
/// SAVE-001 can persist and resume a tick pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TickSnapshot {
    pub world_time: i64,
    pub next_sequence: i64,
    pub lcg: i32,
    pub cave_cooldown: i32,
    pub java_random_state: u64,
    pub entries: Vec<ScheduledTick>,
}

impl TickSnapshot {
    pub const MAGIC: &'static str = "TICKS_SNAPSHOT";
    pub const VERSION: u32 = 1;

    /// Queue part of the combined record.
    #[must_use]
    pub fn queue_snapshot(&self) -> QueueSnapshot {
        QueueSnapshot {
            next_sequence: self.next_sequence,
            entries: self.entries.clone(),
        }
    }

    /// Validate the queue part and rebuild a [`TickQueue`].
    pub fn restore_queue(&self) -> Result<TickQueue, QueueError> {
        let mut queue = TickQueue::new();
        queue.restore(&self.queue_snapshot())?;
        Ok(queue)
    }

    /// Versioned ASCII encoding; decoding and re-encoding is byte-identical.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut text = format!(
            "{} {}\nworld_time {}\nnext_sequence {}\nlcg {}\ncave_cooldown {}\njava_random_state {:016x}\nentries {}\n",
            Self::MAGIC,
            Self::VERSION,
            self.world_time,
            self.next_sequence,
            self.lcg,
            self.cave_cooldown,
            self.java_random_state,
            self.entries.len()
        );
        for tick in &self.entries {
            text.push_str(&format!(
                "{} {} {} {} {} {}\n",
                tick.due, tick.sequence, tick.x, tick.y, tick.z, tick.id
            ));
        }
        text.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, QueueError> {
        let text = std::str::from_utf8(bytes)
            .map_err(|_| QueueError::InvalidEncoding("not UTF-8/ASCII"))?;
        let mut lines = text.split('\n');
        let header = lines
            .next()
            .ok_or(QueueError::InvalidEncoding("missing snapshot header"))?;
        let version = header
            .strip_prefix("TICKS_SNAPSHOT ")
            .ok_or(QueueError::InvalidEncoding("missing snapshot header"))?
            .parse::<u32>()
            .map_err(|_| QueueError::InvalidEncoding("malformed snapshot version"))?;
        if version != Self::VERSION {
            return Err(QueueError::UnsupportedVersion(version));
        }
        let mut world_time = None;
        let mut next_sequence = None;
        let mut lcg = None;
        let mut cave_cooldown = None;
        let mut java_random_state = None;
        let mut entry_count = None;
        for field in [
            "world_time",
            "next_sequence",
            "lcg",
            "cave_cooldown",
            "java_random_state",
            "entries",
        ] {
            let line = lines
                .next()
                .ok_or(QueueError::InvalidEncoding("truncated snapshot header"))?;
            let value = line
                .strip_prefix(field)
                .and_then(|rest| rest.strip_prefix(' '))
                .ok_or(QueueError::InvalidEncoding("snapshot fields out of order"))?;
            match field {
                "world_time" => world_time = Some(parse_i64(value)?),
                "next_sequence" => next_sequence = Some(parse_i64(value)?),
                "lcg" => {
                    lcg = Some(
                        value
                            .parse::<i32>()
                            .map_err(|_| QueueError::InvalidEncoding("malformed lcg"))?,
                    )
                }
                "cave_cooldown" => {
                    cave_cooldown = Some(
                        value
                            .parse::<i32>()
                            .map_err(|_| QueueError::InvalidEncoding("malformed cave cooldown"))?,
                    )
                }
                "java_random_state" => {
                    let state = u64::from_str_radix(value, 16)
                        .map_err(|_| QueueError::InvalidEncoding("malformed java random state"))?;
                    if state > (1 << 48) - 1 {
                        return Err(QueueError::InvalidSnapshot(
                            "java random state exceeds 48 bits",
                        ));
                    }
                    java_random_state = Some(state);
                }
                "entries" => {
                    entry_count = Some(
                        value
                            .parse::<usize>()
                            .map_err(|_| QueueError::InvalidEncoding("malformed entry count"))?,
                    )
                }
                _ => unreachable!(),
            }
        }
        let count = entry_count.ok_or(QueueError::InvalidEncoding("missing entry count"))?;
        if count > MAX_PENDING {
            return Err(QueueError::InvalidSnapshot("too many entries"));
        }
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            let line = lines
                .next()
                .ok_or(QueueError::InvalidEncoding("truncated entry list"))?;
            let fields: Vec<&str> = line.split(' ').collect();
            if fields.len() != 6 {
                return Err(QueueError::InvalidEncoding("malformed entry"));
            }
            let mut values = [0_i64; 6];
            for (slot, field) in values.iter_mut().zip(fields) {
                *slot = field
                    .parse()
                    .map_err(|_| QueueError::InvalidEncoding("malformed entry field"))?;
            }
            entries.push(ScheduledTick::new(
                i32::try_from(values[2])
                    .map_err(|_| QueueError::InvalidEncoding("x outside i32"))?,
                i32::try_from(values[3])
                    .map_err(|_| QueueError::InvalidEncoding("y outside i32"))?,
                i32::try_from(values[4])
                    .map_err(|_| QueueError::InvalidEncoding("z outside i32"))?,
                u8::try_from(values[5])
                    .map_err(|_| QueueError::InvalidEncoding("block id outside byte range"))?,
                values[0],
                values[1],
            ));
        }
        let trailing: Vec<&str> = lines.collect();
        if !(trailing.is_empty() || trailing == [""]) {
            return Err(QueueError::InvalidEncoding("trailing snapshot rows"));
        }
        let snapshot = Self {
            world_time: world_time.ok_or(QueueError::InvalidEncoding("missing world_time"))?,
            next_sequence: next_sequence
                .ok_or(QueueError::InvalidEncoding("missing next_sequence"))?,
            lcg: lcg.ok_or(QueueError::InvalidEncoding("missing lcg"))?,
            cave_cooldown: cave_cooldown
                .ok_or(QueueError::InvalidEncoding("missing cave cooldown"))?,
            java_random_state: java_random_state
                .ok_or(QueueError::InvalidEncoding("missing java random state"))?,
            entries,
        };
        validate_snapshot(snapshot.next_sequence, &snapshot.entries)?;
        Ok(snapshot)
    }
}

fn parse_i64(value: &str) -> Result<i64, QueueError> {
    value
        .parse()
        .map_err(|_| QueueError::InvalidEncoding("malformed integer"))
}

fn validate_snapshot(next_sequence: i64, entries: &[ScheduledTick]) -> Result<(), QueueError> {
    if entries.len() > MAX_PENDING {
        return Err(QueueError::InvalidSnapshot("too many entries"));
    }
    let mut identities = BTreeSet::new();
    let mut sequences = BTreeSet::new();
    let mut previous = None;
    for tick in entries {
        let key = tick.order_key();
        if let Some(previous) = previous
            && key <= previous
        {
            return Err(QueueError::InvalidSnapshot(
                "entries are not strictly ordered by (due, sequence)",
            ));
        }
        previous = Some(key);
        if !sequences.insert(tick.sequence) {
            return Err(QueueError::InvalidSnapshot("duplicate sequence"));
        }
        if !identities.insert(tick.identity()) {
            return Err(QueueError::InvalidSnapshot("duplicate identity"));
        }
        if tick.sequence >= next_sequence {
            return Err(QueueError::InvalidSnapshot(
                "next_sequence is not greater than every sequence",
            ));
        }
    }
    Ok(())
}

type OrderedEntries = BTreeMap<(i64, i64), ScheduledTick>;
type IdentityIndex = BTreeMap<TickIdentity, (i64, i64)>;

fn build_maps(
    next_sequence: i64,
    entries: &[ScheduledTick],
) -> Result<(OrderedEntries, IdentityIndex), QueueError> {
    validate_snapshot(next_sequence, entries)?;
    let mut ordered = BTreeMap::new();
    let mut identities = BTreeMap::new();
    for tick in entries {
        ordered.insert(tick.order_key(), *tick);
        identities.insert(tick.identity(), tick.order_key());
    }
    Ok((ordered, identities))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tick(x: i32, due: i64, sequence: i64) -> ScheduledTick {
        ScheduledTick::new(x, 64, 0, 201, due, sequence)
    }

    #[test]
    fn sequence_is_consumed_even_when_the_tick_is_rejected() {
        let mut queue = TickQueue::new();
        assert_eq!(
            queue.schedule(0, 64, 0, 201, 5, ScheduleContext::new(0, true, false, 201)),
            Ok(ScheduleOutcome::Queued)
        );
        assert_eq!(
            queue.schedule(0, 64, 0, 201, 9, ScheduleContext::new(0, true, false, 201)),
            Ok(ScheduleOutcome::Duplicate)
        );
        assert_eq!(
            queue.schedule(8, 64, 0, 201, 5, ScheduleContext::new(0, false, false, 201)),
            Ok(ScheduleOutcome::Unloaded)
        );
        assert_eq!(queue.next_sequence(), 3);
        assert_eq!(queue.pending(), 1);
        assert_eq!(queue.entries().next().copied(), Some(tick(0, 5, 0)));
    }

    #[test]
    fn due_branch_is_gated_by_id_and_wraps_like_a_java_long() {
        let mut queue = TickQueue::new();
        queue
            .schedule(0, 64, 0, 201, -5, ScheduleContext::new(0, true, false, 201))
            .unwrap();
        queue
            .schedule(1, 64, 0, 0, 7, ScheduleContext::new(100, true, false, 0))
            .unwrap();
        queue
            .schedule(
                2,
                64,
                0,
                201,
                3,
                ScheduleContext::new(i64::MAX - 1, true, false, 201),
            )
            .unwrap();
        let entries: Vec<_> = queue.entries().copied().collect();
        assert_eq!(
            entries[0],
            ScheduledTick::new(2, 64, 0, 201, i64::MIN + 1, 2)
        );
        assert_eq!(entries[1], ScheduledTick::new(0, 64, 0, 201, -5, 0));
        assert_eq!(entries[2], ScheduledTick::new(1, 64, 0, 0, 0, 1));
    }

    #[test]
    fn remote_path_never_queues() {
        let mut queue = TickQueue::new();
        assert_eq!(
            queue.schedule(0, 64, 0, 201, 5, ScheduleContext::new(0, true, true, 201)),
            Ok(ScheduleOutcome::RemoteCallback(ScheduledTick::new(
                0, 64, 0, 201, 0, 0
            )))
        );
        assert_eq!(
            queue.schedule(0, 64, 0, 201, 5, ScheduleContext::new(0, true, true, 202)),
            Ok(ScheduleOutcome::RemoteSkipped)
        );
        assert_eq!(
            queue.schedule(0, 64, 0, 201, 5, ScheduleContext::new(0, false, true, 201)),
            Ok(ScheduleOutcome::RemoteSkipped)
        );
        assert_eq!(queue.next_sequence(), 3);
        assert!(queue.is_empty());
    }

    #[test]
    fn pump_obeys_time_gate_pass_limit_and_removal_before_callback() {
        let mut queue = TickQueue::new();
        for x in 0..3 {
            queue
                .schedule(x, 64, 0, 201, 5, ScheduleContext::new(0, true, false, 201))
                .unwrap();
        }
        let mut seen = Vec::new();
        let outcome = queue
            .pump(4, false, |queue, tick| {
                assert_eq!(queue.pending(), 2 - seen.len());
                seen.push(tick.x);
                Ok::<(), ()>(())
            })
            .unwrap();
        assert_eq!(
            outcome,
            PumpOutcome {
                processed: 0,
                remaining: true
            }
        );
        assert_eq!(seen, Vec::<i32>::new());
        let outcome = queue
            .pump(5, false, |_, tick| {
                seen.push(tick.x);
                Ok::<(), ()>(())
            })
            .unwrap();
        assert_eq!(
            outcome,
            PumpOutcome {
                processed: 3,
                remaining: false
            }
        );
        assert_eq!(seen, vec![0, 1, 2]);
    }

    #[test]
    fn pump_limit_is_taken_once_before_callbacks() {
        let mut queue = TickQueue::new();
        queue
            .schedule(0, 64, 0, 201, 0, ScheduleContext::new(0, true, false, 201))
            .unwrap();
        let outcome = queue
            .pump(0, false, |queue, _| {
                queue
                    .schedule(1, 64, 0, 201, 0, ScheduleContext::new(0, true, false, 201))
                    .unwrap();
                Ok::<(), QueueError>(())
            })
            .unwrap();
        assert_eq!(
            outcome,
            PumpOutcome {
                processed: 1,
                remaining: true
            }
        );
        assert_eq!(queue.pending(), 1);
    }

    #[test]
    fn snapshot_round_trip_is_byte_identical_and_validated() {
        let mut queue = TickQueue::new();
        queue
            .schedule(0, 64, 0, 201, 5, ScheduleContext::new(10, true, false, 201))
            .unwrap();
        queue
            .schedule(1, 64, 0, 201, 1, ScheduleContext::new(10, true, false, 201))
            .unwrap();
        let encoded = queue.encode();
        let decoded = TickQueue::decode(&encoded).unwrap();
        assert_eq!(decoded, queue);
        assert_eq!(decoded.encode(), encoded);

        let mut bad = queue.snapshot();
        bad.next_sequence = 1;
        assert!(matches!(
            TickQueue::new().restore(&bad),
            Err(QueueError::InvalidSnapshot(_))
        ));
        bad = QueueSnapshot {
            next_sequence: 2,
            entries: vec![tick(0, 5, 0), tick(1, 5, 1)],
        };
        bad.entries.swap(0, 1);
        assert!(matches!(
            TickQueue::new().restore(&bad),
            Err(QueueError::InvalidSnapshot(_))
        ));
        bad = queue.snapshot();
        bad.entries[1].sequence = bad.entries[0].sequence;
        assert!(matches!(
            TickQueue::new().restore(&bad),
            Err(QueueError::InvalidSnapshot(_))
        ));
    }

    #[test]
    fn failed_restore_keeps_the_previous_queue() {
        let mut queue = TickQueue::new();
        queue
            .schedule(0, 64, 0, 201, 5, ScheduleContext::new(10, true, false, 201))
            .unwrap();
        let before = queue.clone();
        let mut bad = queue.snapshot();
        bad.next_sequence = -1;
        assert!(queue.restore(&bad).is_err());
        assert_eq!(queue, before);
    }

    #[test]
    fn combined_snapshot_round_trips() {
        let mut queue = TickQueue::new();
        queue
            .schedule(0, 64, 0, 201, 5, ScheduleContext::new(10, true, false, 201))
            .unwrap();
        let mut rng = crate::java_random::JavaRandom::new(7);
        rng.next_int();
        let snapshot = TickSnapshot {
            world_time: 10,
            next_sequence: queue.next_sequence(),
            lcg: -12345,
            cave_cooldown: 77,
            java_random_state: rng.state(),
            entries: queue.snapshot().entries,
        };
        let encoded = snapshot.encode();
        let decoded = TickSnapshot::decode(&encoded).unwrap();
        assert_eq!(decoded, snapshot);
        assert_eq!(decoded.encode(), encoded);
        assert_eq!(decoded.restore_queue().unwrap(), queue);
    }
}
