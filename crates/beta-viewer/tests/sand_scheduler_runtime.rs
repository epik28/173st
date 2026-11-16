#[path = "../src/sand_scheduler_runtime.rs"]
mod sand_scheduler_runtime;
use beta_core::sand_fall::{self, SandTick};
use sand_scheduler_runtime::{SandScheduler, ScheduleError};
use std::collections::BTreeMap;

#[test]
fn scheduling_and_dispatch_match_native_world_fixture() {
    let rows = include_str!("../../../tests/fixtures/sand_schedule_world/native.tsv");
    let mut scheduler = SandScheduler::default();
    let mut blocks = BTreeMap::new();
    let mut name = "";
    let mut count = 0;
    for row in rows.lines().skip(1) {
        let f: Vec<_> = row.split('\t').collect();
        let time: i64 = f[1].parse().unwrap();
        if f[0] != name {
            name = f[0];
            scheduler = SandScheduler::default();
            blocks.clear();
            blocks.insert((0, 64, 0), 12);
            blocks.insert((4, 64, 0), 13);
            assert!(scheduler.schedule(0, (0, 64, 0), 12, true).unwrap());
            if name == "order" {
                assert!(scheduler.schedule(0, (4, 64, 0), 13, true).unwrap());
            }
            if name == "different-id" {
                assert!(scheduler.schedule(0, (0, 64, 0), 13, true).unwrap());
            }
        }
        if time == 1 && name == "dedup" {
            assert!(!scheduler.schedule(time, (0, 64, 0), 12, true).unwrap());
        }
        if time == 2 && name == "stale" {
            blocks.insert((0, 64, 0), 0);
        }
        let available = !(name == "unloaded" && time >= 2);
        let mut events = Vec::new();
        for entry in scheduler.ready(time) {
            if available && blocks.get(&entry.position).copied().unwrap_or(0) == entry.block {
                let (x, y, z) = entry.position;
                match sand_fall::scheduled_tick(y, true, false, |cy| {
                    Some(blocks.get(&(x, cy, z)).copied().unwrap_or(0))
                })
                .unwrap()
                {
                    SandTick::SpawnFallingEntity => {
                        events.push(format!("spawn:{}:{x}:{y}:{z}", entry.block))
                    }
                    SandTick::Unchanged => {}
                    SandTick::InstantFall { .. } => panic!("fixture expects loaded entity path"),
                }
            }
            scheduler.commit(entry).unwrap();
        }
        let actual = if events.is_empty() {
            "-".into()
        } else {
            events.join(",")
        };
        assert_eq!(actual, f[2], "{row}");
        assert_eq!(!scheduler.is_empty(), f[3] == "true", "{row}");
        count += 1;
    }
    assert_eq!(count, 30);
}

#[test]
fn unknown_and_failed_transitions_can_be_retried_without_losing_events() {
    let mut q = SandScheduler::default();
    assert!(!q.schedule(1, (0, 64, 0), 12, false).unwrap());
    assert!(q.schedule(1, (0, 64, 0), 12, true).unwrap());
    assert!(q.ready(3).is_empty());
    let event = q.ready(4)[0];
    assert_eq!(q.ready(5), vec![event]); // caller declined to commit
    assert!(!q.schedule(5, (0, 64, 0), 12, true).unwrap());
    q.commit(event).unwrap();
    assert!(q.is_empty());
    assert_eq!(q.commit(event), Err(ScheduleError::UnknownEvent));
    assert!(q.schedule(5, (0, 64, 0), 12, true).unwrap());
    assert_eq!(
        q.schedule(i64::MAX, (1, 64, 0), 12, true),
        Err(ScheduleError::ClockOverflow)
    );
}

#[test]
fn due_time_precedes_fifo_ties_and_identity_is_released_on_commit() {
    let mut q = SandScheduler::default();
    assert!(q.schedule(10, (1, 64, 0), 12, true).unwrap()); // due 13
    assert!(q.schedule(8, (2, 64, 0), 13, true).unwrap()); // due 11
    assert!(q.schedule(10, (3, 64, 0), 12, true).unwrap()); // due 13, later tie
    assert!(q.ready(10).is_empty());

    let ready = q.ready(13);
    assert_eq!(ready.len(), 3);
    assert_eq!(ready[0].position, (2, 64, 0));
    assert_eq!(ready[0].due, 11);
    assert_eq!(ready[1].position, (1, 64, 0));
    assert_eq!(ready[2].position, (3, 64, 0));

    assert_eq!(q.schedule(13, (1, 64, 0), 12, true), Ok(false));
    q.commit(ready[1]).unwrap();
    assert!(q.schedule(13, (1, 64, 0), 12, true).unwrap());
    assert_eq!(q.ready(13)[1].position, (3, 64, 0));
}

#[test]
fn rejects_unsupported_blocks_and_out_of_world_heights() {
    let mut q = SandScheduler::default();
    assert_eq!(
        q.schedule(0, (0, 64, 0), 1, true),
        Err(ScheduleError::UnsupportedBlock)
    );
    assert_eq!(
        q.schedule(0, (0, 128, 0), 12, true),
        Err(ScheduleError::InvalidPosition)
    );
}
