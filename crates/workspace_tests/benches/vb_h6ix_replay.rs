
#![allow(missing_docs)]

use criterion::{BenchmarkId, Criterion, Throughput};
use std::hint::black_box;
use vb_core::{ActionId, RunId, StepIdx, WorkflowDigest};
use vb_storage::recovery::{ActionReplayTracker, replay_events};
use vb_storage::{EventSeq, JournalEvent};

fn metadata(_name: &str, extra: &str) -> String {
    format!("profile=bench;tool=criterion;bead=vb-h6ix;{}", extra)
}

fn test_digest(byte: u8) -> WorkflowDigest {
    WorkflowDigest::from_bytes([byte; 32])
}


fn bench_replay_single_attempt(c: &mut Criterion) {
    let run = RunId::new(1);
    let _workflow = test_digest(0xAB);

    let events: Vec<JournalEvent> = (0u16..100)
        .flat_map(|i| {
            let action = ActionId::new(i.rem_euclid(10));
            let base_seq = u64::from(i).saturating_mul(2);
            vec![
                JournalEvent::ActionScheduled {
                    run,
                    seq: EventSeq::new(base_seq),
                    step: StepIdx::new(i.rem_euclid(5)),
                    action,
                    attempt: 1,
                },
                JournalEvent::ActionCompletedEvent {
                    run,
                    seq: EventSeq::new(base_seq.saturating_add(1)),
                    step: StepIdx::new(i.rem_euclid(5)),
                    action,
                    attempt: 1,
                },
            ]
        })
        .collect();

    let mut group = c.benchmark_group("vb_h6ix_replay");
    group.throughput(Throughput::Elements(u64::try_from(events.len()).unwrap_or(u64::MAX)));
    group.bench_function(
        BenchmarkId::from_parameter(metadata(
            "replay_single_attempt_100",
            "fixture=single_attempt_100",
        )),
        |b| {
            b.iter(|| {
                let mut tracker = ActionReplayTracker::new();
                black_box(replay_events(black_box(&events), &mut tracker, &[]))
            })
        },
    );
    group.finish();
}


fn bench_replay_mixed_attempts(c: &mut Criterion) {
    let run = RunId::new(1);
    let _workflow = test_digest(0xCD);

    let events: Vec<JournalEvent> = (0u16..100)
        .flat_map(|i| {
            let attempt = if i < 50 { 1 } else { 2 };
            let action = ActionId::new(i.rem_euclid(20));
            let base_seq = u64::from(i).saturating_mul(2);
            vec![
                JournalEvent::ActionScheduled {
                    run,
                    seq: EventSeq::new(base_seq),
                    step: StepIdx::new(i.rem_euclid(5)),
                    action,
                    attempt,
                },
                JournalEvent::ActionCompletedEvent {
                    run,
                    seq: EventSeq::new(base_seq.saturating_add(1)),
                    step: StepIdx::new(i.rem_euclid(5)),
                    action,
                    attempt,
                },
            ]
        })
        .collect();

    let mut group = c.benchmark_group("vb_h6ix_replay");
    group.throughput(Throughput::Elements(u64::try_from(events.len()).unwrap_or(u64::MAX)));
    group.bench_function(
        BenchmarkId::from_parameter(metadata(
            "replay_mixed_attempts_100",
            "fixture=mixed_attempts_100",
        )),
        |b| {
            b.iter(|| {
                let mut tracker = ActionReplayTracker::new();
                black_box(replay_events(black_box(&events), &mut tracker, &[]))
            })
        },
    );
    group.finish();
}


fn bench_replay_many_stale_events(c: &mut Criterion) {
    let run = RunId::new(1);
    let _workflow = test_digest(0xEF);

    let events: Vec<JournalEvent> = (0u16..1000)
        .flat_map(|i| {
            let attempt = if i < 900 { 1 } else { 2 };
            let action = ActionId::new(i.rem_euclid(50));
            let base_seq = u64::from(i).saturating_mul(2);
            vec![
                JournalEvent::ActionScheduled {
                    run,
                    seq: EventSeq::new(base_seq),
                    step: StepIdx::new(i.rem_euclid(10)),
                    action,
                    attempt,
                },
                JournalEvent::ActionCompletedEvent {
                    run,
                    seq: EventSeq::new(base_seq.saturating_add(1)),
                    step: StepIdx::new(i.rem_euclid(10)),
                    action,
                    attempt,
                },
            ]
        })
        .collect();

    let mut group = c.benchmark_group("vb_h6ix_replay");
    group.throughput(Throughput::Elements(u64::try_from(events.len()).unwrap_or(u64::MAX)));
    group.bench_function(
        BenchmarkId::from_parameter(metadata(
            "replay_900_stale_100_latest",
            "fixture=many_stale",
        )),
        |b| {
            b.iter(|| {
                let mut tracker = ActionReplayTracker::new();
                black_box(replay_events(black_box(&events), &mut tracker, &[]))
            })
        },
    );
    group.finish();
}


fn bench_tracker_operations(c: &mut Criterion) {
    let mut group = c.benchmark_group("vb_h6ix_tracker");
    group.bench_function(
        BenchmarkId::from_parameter(metadata("tracker_mark_completed", "surface=tracker_mark")),
        |b| {
            b.iter(|| {
                let mut tracker = ActionReplayTracker::new();
                for i in 0..100 {
                    tracker.mark_completed(ActionId::new(i), StepIdx::ZERO);
                }
                black_box(tracker)
            })
        },
    );
    group.bench_function(
        BenchmarkId::from_parameter(metadata("tracker_is_resolved", "surface=tracker_query")),
        |b| {
            let mut tracker = ActionReplayTracker::new();
            for i in 0..100 {
                tracker.mark_completed(ActionId::new(i), StepIdx::ZERO);
            }
            b.iter(|| {
                for i in 0..100 {
                    black_box(tracker.is_resolved(ActionId::new(i), StepIdx::ZERO));
                }
            })
        },
    );
    group.finish();
}


criterion::criterion_group!(
    vb_h6ix_benches,
    bench_replay_single_attempt,
    bench_replay_mixed_attempts,
    bench_replay_many_stale_events,
    bench_tracker_operations,
);

criterion::criterion_main!(vb_h6ix_benches);
