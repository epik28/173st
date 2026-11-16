//! Bounded sand/gravel scheduled-tick decision from Beta 1.7.3 `gk`.
//!
//! This plans the callback only: it does not run the three-tick scheduler,
//! spawn/tick a falling-block entity, notify neighbors, relight, or persist.
//! `None` means unknown inputs and no decision, never an implicit air block.

/// `true` only for block IDs whose native fall-through result is captured here.
/// `None` means this adapter does not know whether a block is passable.
pub const fn known_passable(id: u8) -> Option<bool> {
    match id {
        0 | 8..=11 | 51 => Some(true),
        1 | 2 | 3 | 12 | 13 => Some(false),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SandTick {
    Unchanged,
    /// The native callback spawns an entity and does not immediately erase the
    /// source; removal and placement belong to that entity's later updates.
    SpawnFallingEntity,
    /// Native synchronous fallback removes the source and, if `Some`, places
    /// the same block at this Y. At/below zero the block is discarded.
    InstantFall {
        landing_y: Option<i32>,
    },
}

/// Plan a tick using the caller's verified block ID at each y. The caller must
/// have already checked that the source is still the scheduled sand/gravel ID.
/// `fully_loaded_radius_32` is the native 64-block-wide area check, not merely
/// the viewer's loaded-chunk boundary. No edits occur on unknown input.
pub fn scheduled_tick(
    source_y: i32,
    fully_loaded_radius_32: bool,
    forced_instant: bool,
    mut block_at: impl FnMut(i32) -> Option<u8>,
) -> Option<SandTick> {
    if source_y < 0 {
        return None;
    }
    let passable = |y: i32, read: &mut dyn FnMut(i32) -> Option<u8>| {
        if y < 0 {
            Some(true)
        } else {
            known_passable(read(y)?)
        }
    };
    if !passable(source_y.checked_sub(1)?, &mut block_at)? {
        return Some(SandTick::Unchanged);
    }
    if fully_loaded_radius_32 && !forced_instant {
        return Some(SandTick::SpawnFallingEntity);
    }
    let mut y = source_y;
    while passable(y - 1, &mut block_at)? && y > 0 {
        y -= 1;
    }
    Some(SandTick::InstantFall {
        landing_y: (y > 0).then_some(y),
    })
}

pub const fn native_schedule_delay() -> u8 {
    3
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_native_synthetic_callbacks() {
        let mut compared = 0;
        for row in include_str!("../../../tests/fixtures/sand_fall/native.tsv")
            .lines()
            .skip(1)
        {
            let f: Vec<_> = row.split('\t').collect();
            if f[0] == "pass" {
                let id: u8 = f[3].parse().unwrap();
                if let Some(actual) = known_passable(id) {
                    assert_eq!(actual, f[6] == "true", "{row}");
                }
            } else if f[0] == "tick" || f[0] == "floor" {
                let id: u8 = f[1].parse().unwrap();
                let y: i32 = f[2].parse().unwrap();
                let other: i32 = f[3].parse().unwrap();
                let loaded = f[4] == "true";
                let forced = f[5] == "true";
                let outcome = scheduled_tick(y, loaded, forced, |cy| {
                    if f[0] == "floor" {
                        Some(if cy == other { 1 } else { 0 })
                    } else if cy == y - 1 && y > 0 {
                        Some(other as u8)
                    } else {
                        Some(0)
                    }
                })
                .unwrap();
                let actual = match outcome {
                    SandTick::Unchanged => "-".to_string(),
                    SandTick::SpawnFallingEntity => "spawn:ju".to_string(),
                    SandTick::InstantFall { landing_y: None } => format!("set:{y}:0"),
                    SandTick::InstantFall {
                        landing_y: Some(landing),
                    } => format!("set:{y}:0,set:{landing}:{id}"),
                };
                assert_eq!(actual, f[6], "{row}");
                compared += 1;
            } else if f[0] == "schedule" {
                assert_eq!(f[6], format!("schedule:{}:3,schedule:{}:3", f[1], f[1]));
                assert_eq!(native_schedule_delay(), 3);
            }
        }
        assert_eq!(compared, 166);
    }

    #[test]
    fn missing_or_unclassified_column_never_commits_a_fall() {
        assert_eq!(scheduled_tick(10, false, false, |_| None), None);
        assert_eq!(scheduled_tick(10, false, false, |_| Some(54)), None);
        assert_eq!(
            scheduled_tick(10, false, false, |y| (y > 5).then_some(0)),
            None
        );
        assert_eq!(scheduled_tick(-1, false, false, |_| Some(0)), None);
    }
}
