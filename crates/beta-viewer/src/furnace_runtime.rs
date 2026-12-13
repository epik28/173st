//! Bounded in-memory furnace ticking for the viewer.
//!
//! The native `TileEntityFurnace` ticks at 20 Hz while its chunk is loaded.
//! This viewer keeps at most [`MAX_FURNACES`] furnace states, ticks only the
//! ones the caller's activation predicate reports (the open furnace screen or
//! a furnace within [`NEARBY_RADIUS`] of the player), and never writes to a
//! save. Catch-up after a long frame is capped at [`MAX_TICKS_PER_UPDATE`]
//! native ticks, so a slow frame cannot spiral.

use std::{collections::BTreeMap, time::Duration};

use beta_core::furnace::{self, FurnaceEvent, FurnaceState, FurnaceWorld};

/// Native world tick length (20 Hz).
pub const TICK: Duration = Duration::from_millis(50);
/// Bound on simultaneously retained furnace states.
pub const MAX_FURNACES: usize = 8;
/// Furnaces within this many blocks of the player keep ticking.
pub const NEARBY_RADIUS: f64 = 8.0;
/// Upper bound on catch-up ticks performed by one [`FurnaceRuntime::advance`].
pub const MAX_TICKS_PER_UPDATE: u32 = 4;

/// Block position of one furnace.
pub type FurnacePos = [i32; 3];

/// Reasons a furnace cannot be registered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FurnaceRuntimeError {
    /// [`MAX_FURNACES`] states are already retained.
    Capacity,
}

impl std::fmt::Display for FurnaceRuntimeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Capacity => write!(formatter, "furnace runtime capacity reached"),
        }
    }
}

impl std::error::Error for FurnaceRuntimeError {}

/// One empty native furnace (`sk` defaults: no items, zero timers).
pub fn empty_furnace() -> FurnaceState {
    FurnaceState::new([None; 3], 0, 0, 0).expect("empty furnace state is valid")
}

/// An empty, cold furnace that can be evicted without losing work.
fn is_pristine(state: &FurnaceState) -> bool {
    state.slots().iter().all(Option::is_none)
        && state.burn_time() == 0
        && state.current_item_burn_time() == 0
        && state.cook_time() == 0
}

/// Whether the player at `player` is within `radius` blocks of `position`.
#[must_use]
pub fn is_near(player: [f64; 3], position: FurnacePos, radius: f64) -> bool {
    if radius <= 0.0 {
        return false;
    }
    let dx = player[0] - f64::from(position[0]);
    let dy = player[1] - f64::from(position[1]);
    let dz = player[2] - f64::from(position[2]);
    dx * dx + dy * dy + dz * dz <= radius * radius
}

/// Bounded set of disposable in-memory furnace states plus their 20 Hz clock.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FurnaceRuntime {
    furnaces: BTreeMap<FurnacePos, FurnaceState>,
    accumulator: Duration,
    total_ticks: u64,
    last_events: Vec<(FurnacePos, FurnaceEvent)>,
}

impl FurnaceRuntime {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register an empty furnace at `position`. Existing entries are kept, so
    /// reopening a furnace preserves its items and timers. When the runtime is
    /// full, one pristine (empty, cold) furnace is evicted; if every retained
    /// furnace holds work the request is rejected atomically.
    pub fn ensure(&mut self, position: FurnacePos) -> Result<(), FurnaceRuntimeError> {
        if self.furnaces.contains_key(&position) {
            return Ok(());
        }
        if self.furnaces.len() >= MAX_FURNACES {
            let pristine = self
                .furnaces
                .iter()
                .find(|(_, state)| is_pristine(state))
                .map(|(position, _)| *position)
                .ok_or(FurnaceRuntimeError::Capacity)?;
            self.furnaces.remove(&pristine);
        }
        self.furnaces.insert(position, empty_furnace());
        Ok(())
    }

    #[must_use]
    pub fn state(&self, position: FurnacePos) -> Option<&FurnaceState> {
        self.furnaces.get(&position)
    }

    pub fn state_mut(&mut self, position: FurnacePos) -> Option<&mut FurnaceState> {
        self.furnaces.get_mut(&position)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.furnaces.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.furnaces.is_empty()
    }

    /// Number of native ticks performed since the runtime was created.
    #[must_use]
    pub const fn total_ticks(&self) -> u64 {
        self.total_ticks
    }

    /// Ordered events emitted by the most recent [`Self::advance`].
    #[must_use]
    pub fn last_events(&self) -> &[(FurnacePos, FurnaceEvent)] {
        &self.last_events
    }

    /// Discard the accumulated wall time (used when the viewer clock jumps).
    pub fn clear_clock(&mut self) {
        self.accumulator = Duration::ZERO;
    }

    /// Advance the fixed 20 Hz clock by `elapsed` and tick every furnace for
    /// which `is_active` is true. Returns the number of 20 Hz steps performed.
    ///
    /// At most [`MAX_TICKS_PER_UPDATE`] steps run per call; any excess wall
    /// time is dropped instead of being replayed later.
    pub fn advance(&mut self, elapsed: Duration, is_active: impl Fn(FurnacePos) -> bool) -> u32 {
        self.last_events.clear();
        self.accumulator = self.accumulator.saturating_add(elapsed);
        let tick_ms = TICK.as_millis();
        let due = self.accumulator.as_millis() / tick_ms;
        let performed = due.min(u128::from(MAX_TICKS_PER_UPDATE)) as u32;
        for _ in 0..performed {
            for (position, state) in &mut self.furnaces {
                if !is_active(*position) {
                    continue;
                }
                let ticked = furnace::tick(state, FurnaceWorld { remote: false });
                for event in ticked.events {
                    self.last_events.push((*position, event));
                }
            }
        }
        self.accumulator = self
            .accumulator
            .saturating_sub(TICK.saturating_mul(performed));
        if due > u128::from(performed) {
            self.accumulator =
                Duration::from_millis((self.accumulator.as_millis() % tick_ms) as u64);
        }
        self.total_ticks += u64::from(performed);
        performed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use beta_core::furnace::{FurnaceEvent, FurnaceStack};

    fn coal_furnace() -> FurnaceState {
        let iron = FurnaceStack::new(15, 1, 0).unwrap();
        let coal = FurnaceStack::new(263, 1, 0).unwrap();
        FurnaceState::new([Some(iron), Some(coal), None], 0, 0, 0).unwrap()
    }

    #[test]
    fn fixed_step_clock_ticks_at_twenty_hz() {
        let mut runtime = FurnaceRuntime::new();
        runtime.ensure([0, 64, 0]).unwrap();
        assert_eq!(runtime.advance(Duration::from_millis(49), |_| true), 0);
        assert_eq!(runtime.advance(Duration::from_millis(1), |_| true), 1);
        assert_eq!(runtime.total_ticks(), 1);
        assert_eq!(runtime.advance(Duration::from_millis(100), |_| true), 2);
        assert_eq!(runtime.total_ticks(), 3);
    }

    #[test]
    fn inactive_furnace_does_not_tick_but_active_one_does() {
        let mut runtime = FurnaceRuntime::new();
        let position = [10, 64, -3];
        runtime.ensure(position).unwrap();
        *runtime.state_mut(position).unwrap() = coal_furnace();
        let before = runtime.state(position).unwrap().clone();
        assert_eq!(runtime.advance(TICK, |_| false), 1);
        assert_eq!(runtime.state(position).unwrap(), &before);
        assert_eq!(runtime.advance(TICK, |pos| pos == position), 1);
        let after = runtime.state(position).unwrap();
        assert_eq!(after.burn_time(), 1600);
        assert_eq!(
            runtime.last_events(),
            &[
                (position, FurnaceEvent::Lit(true)),
                (position, FurnaceEvent::MarkDirty)
            ]
        );
    }

    #[test]
    fn capacity_is_bounded_and_rejection_is_atomic() {
        let mut runtime = FurnaceRuntime::new();
        for index in 0..MAX_FURNACES {
            runtime.ensure([index as i32, 64, 0]).unwrap();
        }
        assert_eq!(runtime.len(), MAX_FURNACES);
        // A pristine furnace is evicted instead of growing the map.
        assert_eq!(runtime.ensure([99, 64, 0]), Ok(()));
        assert_eq!(runtime.len(), MAX_FURNACES);
        assert!(runtime.state([99, 64, 0]).is_some());
        // With work in every retained furnace the request is rejected and the
        // map is unchanged.
        for (index, (_, state)) in runtime.furnaces.iter_mut().enumerate() {
            *state = FurnaceState::new(
                [Some(FurnaceStack::new(15, 1, 0).unwrap()), None, None],
                index as i32,
                0,
                0,
            )
            .unwrap();
        }
        assert_eq!(
            runtime.ensure([123, 64, 0]),
            Err(FurnaceRuntimeError::Capacity)
        );
        assert_eq!(runtime.len(), MAX_FURNACES);
        assert!(runtime.state([123, 64, 0]).is_none());
        // Re-ensuring an existing position never allocates a new slot.
        assert_eq!(runtime.ensure([99, 64, 0]), Ok(()));
        assert_eq!(runtime.len(), MAX_FURNACES);
    }

    #[test]
    fn catch_up_is_capped_and_excess_time_is_dropped() {
        let mut runtime = FurnaceRuntime::new();
        runtime.ensure([0, 64, 0]).unwrap();
        assert_eq!(
            runtime.advance(Duration::from_millis(1000), |_| true),
            MAX_TICKS_PER_UPDATE
        );
        // The backlog was dropped, not replayed: one more tick needs 50 ms.
        assert_eq!(runtime.advance(Duration::from_millis(49), |_| true), 0);
        assert_eq!(runtime.advance(Duration::from_millis(1), |_| true), 1);
    }

    #[test]
    fn clear_clock_discards_partial_and_is_idempotent() {
        let mut runtime = FurnaceRuntime::new();
        runtime.ensure([0, 64, 0]).unwrap();
        runtime.advance(Duration::from_millis(49), |_| true);
        runtime.clear_clock();
        runtime.clear_clock();
        assert_eq!(runtime.advance(Duration::from_millis(49), |_| true), 0);
    }

    #[test]
    fn proximity_gate_is_inclusive_and_bounded() {
        let player = [0.0, 64.0, 0.0];
        assert!(is_near(player, [0, 64, 0], NEARBY_RADIUS));
        assert!(is_near(player, [8, 64, 0], NEARBY_RADIUS));
        assert!(!is_near(player, [9, 64, 0], NEARBY_RADIUS));
        assert!(!is_near(player, [0, 64, 0], 0.0));
        assert!(!is_near([100.0, 64.0, 0.0], [0, 64, 0], NEARBY_RADIUS));
    }
}
