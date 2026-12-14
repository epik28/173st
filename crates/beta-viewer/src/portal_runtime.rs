//! Nether portal contact and the `timeInPortal` timer.
//!
//! Native `dc` (EntityPlayerSP) owns `timeInPortal: f32` and `inPortal: bool`;
//! `ak.a(fd, III, sn)` marks `inPortal` when the player box touches a portal
//! block, and the client player update consumes the flag:
//!
//! * contact: play `portal.trigger` when the timer is exactly zero, add
//!   `0.0125`, clamp at `1.0`; crossing `1.0` plays `portal.travel` and asks
//!   for a dimension switch;
//! * no contact: subtract `0.05`, clamp at zero.
//!
//! The viewer has no dimension switch, so crossing the threshold only logs the
//! two events. State is in-memory and disposable; nothing is written back to a
//! save.

use beta_core::geometry::Aabb;

/// Native portal block id (`uu.bf`/`ak`).
pub const PORTAL_BLOCK_ID: u8 = 90;
/// Native `dc` float increment per contacting tick.
pub const TIME_IN_PORTAL_PER_TICK: f32 = 0.0125;
/// Native `dc` float decay per non-contacting tick.
pub const TIME_IN_PORTAL_DECAY: f32 = 0.05;
/// Native travel threshold (`timeInPortal >= 1.0F`).
pub const TIME_IN_PORTAL_TRAVEL: f32 = 1.0;

/// The two native portal sounds, logged instead of played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortalEvent {
    Trigger,
    Travel,
}

impl PortalEvent {
    #[must_use]
    pub const fn native_name(self) -> &'static str {
        match self {
            Self::Trigger => "portal.trigger",
            Self::Travel => "portal.travel",
        }
    }
}

/// Result of one 20 Hz contact tick.
#[derive(Debug, Clone, PartialEq)]
pub struct PortalTick {
    pub time_in_portal: f32,
    pub events: Vec<PortalEvent>,
}

/// Native `dc.timeInPortal` state; `inPortal` is the caller's contact input.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PortalRuntime {
    time_in_portal: f32,
}

impl PortalRuntime {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            time_in_portal: 0.0,
        }
    }

    #[must_use]
    pub const fn time_in_portal(&self) -> f32 {
        self.time_in_portal
    }

    /// One client-player update tick with the portal-contact flag.
    pub fn tick(&mut self, in_portal: bool) -> PortalTick {
        let mut events = Vec::new();
        if in_portal {
            if self.time_in_portal == 0.0 {
                events.push(PortalEvent::Trigger);
            }
            let before = self.time_in_portal;
            self.time_in_portal += TIME_IN_PORTAL_PER_TICK;
            if self.time_in_portal >= TIME_IN_PORTAL_TRAVEL {
                self.time_in_portal = TIME_IN_PORTAL_TRAVEL;
                // Native switches dimension on the crossing; the viewer has no
                // switch, so it logs the event once per crossing instead of
                // once per held tick.
                if before < TIME_IN_PORTAL_TRAVEL {
                    events.push(PortalEvent::Travel);
                }
            }
        } else {
            if self.time_in_portal > 0.0 {
                self.time_in_portal -= TIME_IN_PORTAL_DECAY;
            }
            if self.time_in_portal < 0.0 {
                self.time_in_portal = 0.0;
            }
        }
        PortalTick {
            time_in_portal: self.time_in_portal,
            events,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortalContactError<E> {
    InvalidArea,
    Block(E),
}

/// Portal block cells whose unit cube overlaps `area`, in ascending
/// (x, y, z) order. Missing/unloaded cells are treated like air, matching the
/// viewer's bounded collision queries. On any block error the whole result is
/// discarded and returned as `Err`, so no partial cell list escapes.
pub fn portal_cells<E>(
    area: Aabb,
    mut block: impl FnMut(i32, i32, i32) -> Result<Option<u8>, E>,
) -> Result<Vec<(i32, i32, i32)>, PortalContactError<E>> {
    if (0..3).any(|axis| {
        !area.min[axis].is_finite()
            || !area.max[axis].is_finite()
            || area.min[axis] > area.max[axis]
            || area.max[axis] - area.min[axis] > 32.0
    }) {
        return Err(PortalContactError::InvalidArea);
    }
    let lo = area.min.map(|value| value.floor() as i32);
    let hi = area.max.map(|value| value.floor() as i32);
    let mut cells = Vec::new();
    for x in lo[0]..=hi[0] {
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                let cube = Aabb::new(
                    [f64::from(x), f64::from(y), f64::from(z)],
                    [f64::from(x) + 1.0, f64::from(y) + 1.0, f64::from(z) + 1.0],
                );
                if !area.intersects(cube) {
                    continue;
                }
                if block(x, y, z).map_err(PortalContactError::Block)? == Some(PORTAL_BLOCK_ID) {
                    cells.push((x, y, z));
                }
            }
        }
    }
    Ok(cells)
}

/// Convenience wrapper for the per-tick contact flag.
pub fn in_portal_contact<E>(
    area: Aabb,
    block: impl FnMut(i32, i32, i32) -> Result<Option<u8>, E>,
) -> Result<bool, PortalContactError<E>> {
    Ok(!portal_cells(area, block)?.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player_box() -> Aabb {
        Aabb::new([0.2, 0.0, 0.2], [0.8, 1.8, 0.8])
    }

    #[test]
    fn contact_accumulates_exactly_like_native_floats() {
        let mut runtime = PortalRuntime::new();
        let first = runtime.tick(true);
        assert_eq!(first.events, vec![PortalEvent::Trigger]);
        assert_eq!(first.time_in_portal.to_bits(), 0.0125_f32.to_bits());
        let mut travel_tick = None;
        for tick in 2..=200 {
            let result = runtime.tick(true);
            if result.events.contains(&PortalEvent::Travel) {
                travel_tick = Some(tick);
                break;
            }
        }
        let travel_tick = travel_tick.expect("contact reaches the travel threshold");
        // f32 accumulation is rounded, so the exact crossing tick is pinned.
        assert_eq!(travel_tick, 81);
        assert_eq!(runtime.time_in_portal(), 1.0);
        // Holding contact after the threshold does not repeat travel.
        let held = runtime.tick(true);
        assert!(held.events.is_empty());
        assert_eq!(held.time_in_portal, 1.0);
    }

    #[test]
    fn leaving_decays_and_clamps_at_zero() {
        let mut runtime = PortalRuntime::new();
        for _ in 0..81 {
            runtime.tick(true);
        }
        assert_eq!(runtime.time_in_portal(), 1.0);
        for _ in 0..20 {
            runtime.tick(false);
        }
        assert_eq!(runtime.time_in_portal(), 0.0);
        for _ in 0..5 {
            assert_eq!(runtime.tick(false).time_in_portal, 0.0);
        }
        // Re-entry after a full decay triggers again.
        assert_eq!(runtime.tick(true).events, vec![PortalEvent::Trigger]);
    }

    #[test]
    fn partial_decay_keeps_float_state() {
        let mut runtime = PortalRuntime::new();
        for _ in 0..8 {
            runtime.tick(true);
        }
        let before = runtime.time_in_portal();
        let after = runtime.tick(false).time_in_portal;
        assert_eq!(after.to_bits(), (before - 0.05).to_bits());
    }

    #[test]
    fn contact_scan_finds_only_overlapping_portal_cells() {
        let cells = portal_cells(player_box(), |x, y, z| {
            Ok::<_, ()>(if (x, y, z) == (0, 1, 0) {
                Some(90)
            } else {
                None
            })
        })
        .unwrap();
        assert_eq!(cells, vec![(0, 1, 0)]);
        let contact = in_portal_contact(player_box(), |_, _, _| Ok::<_, ()>(Some(90))).unwrap();
        assert!(contact);
        // A box touching a cell boundary does not overlap it.
        let touching = Aabb::new([1.0, 0.0, 0.0], [1.6, 1.8, 0.6]);
        let cells = portal_cells(touching, |_, _, _| Ok::<_, ()>(Some(90))).unwrap();
        assert_eq!(cells, vec![(1, 0, 0), (1, 1, 0)]);
    }

    #[test]
    fn block_error_is_atomic() {
        let mut calls = 0;
        let result = portal_cells(player_box(), |_, _, _| {
            calls += 1;
            if calls == 2 {
                Err("unloaded")
            } else {
                Ok(Some(90))
            }
        });
        assert_eq!(result, Err(PortalContactError::Block("unloaded")));
    }

    #[test]
    fn invalid_area_is_rejected_before_querying() {
        let mut called = false;
        let result = portal_cells(
            Aabb::new([f64::NAN, 0.0, 0.0], [1.0, 1.0, 1.0]),
            |_, _, _| {
                called = true;
                Ok::<_, ()>(None)
            },
        );
        assert_eq!(result, Err(PortalContactError::InvalidArea));
        assert!(!called);
        let too_wide = Aabb::new([0.0; 3], [33.0, 1.0, 1.0]);
        assert_eq!(
            portal_cells(too_wide, |_, _, _| Ok::<_, ()>(None)),
            Err(PortalContactError::InvalidArea)
        );
    }
}
