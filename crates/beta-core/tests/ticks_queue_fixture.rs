//! Focused scheduled-tick queue checks against the frozen TICKS-001-C01-Q corpus.
//!
//! These are unit-level invariants (native ordering, identity de-duplication,
//! sequence consumption, snapshot round-trips); byte-exact parity is checked by
//! the `ticks_queue_probe` example and the strict parity runner.

use std::collections::BTreeSet;

use beta_core::tick_queue::{
    QueueSnapshot, ScheduleContext, ScheduleOutcome, ScheduledTick, TickIdentity, TickQueue,
    TickSnapshot,
};

const NATIVE: &str = include_str!("../../../tests/fixtures/ticks_queue/native.tsv");

#[derive(Debug)]
struct Step {
    case: String,
    label: String,
    queue: Vec<ScheduledTick>,
    queue_summary: Option<(usize, ScheduledTick, ScheduledTick)>,
    identities: Vec<TickIdentity>,
    pump: String,
    qy_f: i64,
    e_size: usize,
    f_size: usize,
    draws: i64,
}

fn parse_entry(text: &str) -> ScheduledTick {
    let values: Vec<i64> = text.split(':').map(|v| v.parse().unwrap()).collect();
    assert_eq!(values.len(), 6, "{text}");
    ScheduledTick::new(
        i32::try_from(values[0]).unwrap(),
        i32::try_from(values[1]).unwrap(),
        i32::try_from(values[2]).unwrap(),
        u8::try_from(values[3]).unwrap(),
        values[4],
        values[5],
    )
}

fn parse_identity(text: &str) -> TickIdentity {
    let values: Vec<i64> = text.split(':').map(|v| v.parse().unwrap()).collect();
    assert_eq!(values.len(), 4, "{text}");
    TickIdentity::new(
        i32::try_from(values[0]).unwrap(),
        i32::try_from(values[1]).unwrap(),
        i32::try_from(values[2]).unwrap(),
        u8::try_from(values[3]).unwrap(),
    )
}

fn parse_steps() -> Vec<Step> {
    let mut steps = Vec::new();
    let mut case = String::new();
    let mut label = String::new();
    let mut queue = Vec::new();
    let mut queue_summary = None;
    let mut identities = Vec::new();
    for line in NATIVE.lines() {
        let mut fields = line.split('\t');
        match fields.next().unwrap() {
            "case" => case = fields.next().unwrap().to_string(),
            "step" => label = fields.next().unwrap().to_string(),
            "queue" => {
                let rest: Vec<&str> = fields.collect();
                let value = rest.first().copied().unwrap_or("");
                if value.starts_with("count=") {
                    assert_eq!(rest.len(), 3);
                    let count = value.strip_prefix("count=").unwrap().parse().unwrap();
                    let first = parse_entry(rest[1].strip_prefix("first=").unwrap());
                    let last = parse_entry(rest[2].strip_prefix("last=").unwrap());
                    queue_summary = Some((count, first, last));
                } else if value.is_empty() {
                    queue = Vec::new();
                } else {
                    assert_eq!(rest.len(), 1);
                    queue = value.split(',').map(parse_entry).collect();
                }
            }
            "identities" => {
                let value = fields.next().unwrap_or("");
                if !value.is_empty() && !value.starts_with("count=") {
                    identities = value.split(';').map(parse_identity).collect();
                }
            }
            "summary" => {
                let mut pump = String::new();
                let (mut qy_f, mut e_size, mut f_size, mut draws) = (0, 0, 0, 0);
                for field in fields {
                    let (key, value) = field.split_once('=').unwrap();
                    match key {
                        "pump" => pump = value.to_string(),
                        "qy_f" => qy_f = value.parse().unwrap(),
                        "e_size" => e_size = value.parse().unwrap(),
                        "f_size" => f_size = value.parse().unwrap(),
                        "draws" => draws = value.parse().unwrap(),
                        _ => {}
                    }
                }
                steps.push(Step {
                    case: case.clone(),
                    label: label.clone(),
                    queue: std::mem::take(&mut queue),
                    queue_summary: queue_summary.take(),
                    identities: std::mem::take(&mut identities),
                    pump,
                    qy_f,
                    e_size,
                    f_size,
                    draws,
                });
            }
            _ => {}
        }
    }
    steps
}

#[test]
fn every_frozen_queue_snapshot_restores_round_trips_and_matches_identities() {
    let steps = parse_steps();
    assert!(!steps.is_empty());
    let mut restored = 0;
    for step in &steps {
        if step.queue_summary.is_some() {
            continue;
        }
        assert_eq!(
            step.queue.len(),
            step.e_size,
            "{}/{}",
            step.case,
            step.label
        );
        assert_eq!(
            step.identities.len(),
            step.f_size,
            "{}/{}",
            step.case,
            step.label
        );
        let mut seen_sequences = BTreeSet::new();
        let mut previous = None;
        for tick in &step.queue {
            if let Some(previous) = previous {
                assert!(
                    tick.order_key() > previous,
                    "{}/{}: native order",
                    step.case,
                    step.label
                );
            }
            previous = Some(tick.order_key());
            assert!(seen_sequences.insert(tick.sequence));
            assert!(tick.sequence < step.qy_f);
        }
        let identities: BTreeSet<TickIdentity> =
            step.queue.iter().map(ScheduledTick::identity).collect();
        assert_eq!(
            identities,
            step.identities.iter().copied().collect(),
            "{}/{}",
            step.case,
            step.label
        );

        let snapshot = QueueSnapshot {
            next_sequence: step.qy_f,
            entries: step.queue.clone(),
        };
        let mut queue = TickQueue::new();
        queue.restore(&snapshot).unwrap();
        queue.check_invariant().unwrap();
        assert_eq!(queue.snapshot(), snapshot);
        let encoded = queue.encode();
        let decoded = TickQueue::decode(&encoded).unwrap();
        assert_eq!(decoded, queue);
        assert_eq!(decoded.encode(), encoded);
        restored += 1;
    }
    assert!(restored > 30, "only {restored} snapshots restored");
}

#[test]
fn sequence_is_consumed_by_duplicates_unloaded_remote_and_zero_id() {
    let mut queue = TickQueue::new();
    let context = ScheduleContext::new(0, true, false, 201);
    assert_eq!(
        queue.schedule(0, 64, 0, 201, 5, context),
        Ok(ScheduleOutcome::Queued)
    );
    assert_eq!(
        queue.schedule(0, 64, 0, 201, 9, context),
        Ok(ScheduleOutcome::Duplicate)
    );
    assert_eq!(queue.entries().next().unwrap().due, 5);
    assert_eq!(
        queue.schedule(0, 64, 0, 201, 5, ScheduleContext::new(0, false, false, 201)),
        Ok(ScheduleOutcome::Unloaded)
    );
    assert_eq!(
        queue.schedule(0, 64, 0, 201, 5, ScheduleContext::new(0, true, true, 201)),
        Ok(ScheduleOutcome::RemoteCallback(ScheduledTick::new(
            0, 64, 0, 201, 0, 3
        )))
    );
    assert_eq!(queue.next_sequence(), 4);
}

#[test]
fn due_time_wraps_like_a_java_long() {
    // Frozen C01 case due-overflow-wrap stores this exact entry.
    let step = parse_steps()
        .into_iter()
        .find(|step| step.case == "due-overflow-wrap" && step.label == "schedule")
        .unwrap();
    let expected = step.queue[0];
    assert_eq!(expected.due, i64::MIN + 1);
    let mut queue = TickQueue::new();
    queue
        .schedule(
            0,
            64,
            0,
            201,
            3,
            ScheduleContext::new(i64::MAX - 1, true, false, 201),
        )
        .unwrap();
    assert_eq!(queue.entries().next().unwrap().due, expected.due);
}

#[test]
fn pump_limit_and_remaining_flag_match_the_frozen_summary() {
    let steps: Vec<Step> = parse_steps()
        .into_iter()
        .filter(|step| step.case == "pump-limit-1000")
        .collect();
    assert_eq!(steps.len(), 3);
    let (count, first, last) = steps[0].queue_summary.as_ref().unwrap();
    assert_eq!(
        (*count, steps[0].pump.as_str(), steps[0].e_size),
        (1001, "none", 1001)
    );
    assert_eq!((first.sequence, last.sequence), (0, 1000));
    assert_eq!(steps[1].queue.len(), 1);
    assert_eq!(steps[1].queue[0].sequence, 1000);
    assert_eq!((steps[1].pump.as_str(), steps[1].e_size), ("1", 1));
    assert!(steps[2].queue.is_empty());
    assert_eq!((steps[2].pump.as_str(), steps[2].e_size), ("0", 0));
    assert_eq!((steps[0].draws, steps[1].draws, steps[2].draws), (0, 0, 0));
}

#[test]
fn combined_snapshot_round_trips_a_frozen_queue() {
    let step = parse_steps()
        .into_iter()
        .find(|step| step.label == "pump-at-due")
        .unwrap();
    let snapshot = TickSnapshot {
        world_time: 5,
        next_sequence: step.qy_f,
        lcg: 1,
        cave_cooldown: 2,
        java_random_state: 0x1234_5678_9abc,
        entries: step.queue.clone(),
    };
    let encoded = snapshot.encode();
    assert_eq!(TickSnapshot::decode(&encoded).unwrap(), snapshot);
    assert_eq!(
        snapshot.restore_queue().unwrap().snapshot(),
        QueueSnapshot {
            next_sequence: step.qy_f,
            entries: step.queue,
        }
    );
}
