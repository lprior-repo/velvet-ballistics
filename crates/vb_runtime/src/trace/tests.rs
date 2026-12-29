#![forbid(unsafe_code)]

use crate::trace::{RunId, TraceEvent, TraceRing};
use vb_core::action::ActionFailureCode;
use vb_core::ids::{SlotIdx, StepIdx};

#[test]
fn new_creates_with_configured_capacity() {
    let ring = TraceRing::new(8);
    assert_eq!(ring.capacity(), 8);
}

#[test]
fn terminal_event_detection_covers_requested_capacities_zero_through_sixty_four() {
    let target = RunId::new(7);
    let other = RunId::new(99);

    for capacity in 0..=64 {
        let mut ring = TraceRing::new(capacity);
        assert_eq!(ring.capacity(), capacity.max(1));
        assert!(ring.push(TraceEvent::RunFinished { run: target }));
        let _ = ring.push(TraceEvent::StepStarted {
            run: target,
            step: StepIdx::new(0),
        });
        let _ = ring.push(TraceEvent::RunSubmitted { run: other });

        assert_eq!(
            ring.has_terminal_event_for_run(target),
            capacity.max(1) >= 3
        );
        assert!(!ring.has_terminal_event_for_run(other));

        let _ = ring.push(TraceEvent::RunFinished { run: target });
        assert!(ring.has_terminal_event_for_run(target));

        let empty = TraceRing::new(capacity);
        assert!(!empty.has_terminal_event_for_run(target));

        let mut failed = TraceRing::new(capacity);
        let _ = failed.push(TraceEvent::RunFailed { run: target });
        assert!(failed.has_terminal_event_for_run(target));

        let mut cancelled = TraceRing::new(capacity);
        let _ = cancelled.push(TraceEvent::RunCancelled { run: target });
        assert!(cancelled.has_terminal_event_for_run(target));
    }
}

#[test]
fn push_succeeds_when_ring_has_space() {
    let mut ring = TraceRing::new(4);
    let event = TraceEvent::RunSubmitted { run: RunId::new(1) };
    assert_eq!(ring.push(event), true);
    assert_eq!(ring.dropped(), 0);
}

#[test]
fn pending_len_and_pending_is_empty_track_drainable_ring_events() {
    let mut ring = TraceRing::new(4);
    assert_eq!(ring.pending_len(), 0);
    assert_eq!(ring.pending_is_empty(), true);

    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(1) }),
        true
    );
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(2) }),
        true
    );

    assert_eq!(ring.pending_len(), 2);
    assert_eq!(ring.pending_is_empty(), false);

    let mut drained = Vec::new();
    ring.drain_into(1, &mut drained);
    assert_eq!(ring.pending_len(), 1);
    assert_eq!(ring.pending_is_empty(), false);

    let remaining = ring.drain();
    assert_eq!(remaining.len(), 1);
    assert_eq!(ring.pending_len(), 0);
    assert_eq!(ring.pending_is_empty(), true);
}

#[test]
fn pending_len_and_pending_is_empty_ignore_retained_snapshot_history_after_drain() {
    let mut ring = TraceRing::new(4);
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(7) }),
        true
    );

    let drained = ring.drain();
    assert_eq!(drained.len(), 1);

    let snapshot = ring.snapshot_for_run(RunId::new(7), 4);
    assert_eq!(snapshot.len(), 1);
    assert_eq!(ring.pending_len(), 0);
    assert_eq!(ring.pending_is_empty(), true);
    assert_eq!(ring.history_len(), 1);
    assert_eq!(ring.history_is_empty(), false);
}

#[test]
fn pending_len_and_history_len_track_independent_queues() {
    let mut ring = TraceRing::new(4);
    assert_eq!(ring.pending_len(), 0);
    assert_eq!(ring.history_len(), 0);
    assert_eq!(ring.pending_is_empty(), true);
    assert_eq!(ring.history_is_empty(), true);

    let n: usize = 3;
    for i in 0..n {
        assert_eq!(
            ring.push(TraceEvent::RunSubmitted {
                run: RunId::new(i as u64 + 1)
            }),
            true
        );
    }

    assert_eq!(ring.pending_len(), n);
    assert_eq!(ring.history_len(), n);
    assert_eq!(ring.pending_is_empty(), false);
    assert_eq!(ring.history_is_empty(), false);

    let drained = ring.drain();
    assert_eq!(drained.len(), n);

    assert_eq!(ring.pending_len(), 0);
    assert_eq!(ring.pending_is_empty(), true);
    assert_eq!(ring.history_len(), n);
    assert_eq!(ring.history_is_empty(), false);
}

#[test]
fn push_returns_false_when_ring_is_full() {
    let mut ring = TraceRing::new(1);
    let event1 = TraceEvent::RunSubmitted { run: RunId::new(1) };
    let event2 = TraceEvent::RunSubmitted { run: RunId::new(2) };
    assert_eq!(ring.push(event1), true);
    assert_eq!(ring.push(event2), false);
    assert_eq!(ring.dropped(), 1);
}

#[test]
fn drain_returns_all_pushed_events() {
    let mut ring = TraceRing::new(8);
    let e1 = TraceEvent::RunSubmitted { run: RunId::new(1) };
    let e2 = TraceEvent::StepStarted {
        run: RunId::new(1),
        step: StepIdx::new(0),
    };
    let e3 = TraceEvent::StepEnded {
        run: RunId::new(1),
        step: StepIdx::new(0),
    };
    assert_eq!(ring.push(e1.clone()), true);
    assert_eq!(ring.push(e2.clone()), true);
    assert_eq!(ring.push(e3.clone()), true);
    let events = ring.drain();
    assert_eq!(events.len(), 3);
    assert_eq!(events.get(0), Some(&e1));
    assert_eq!(events.get(1), Some(&e2));
    assert_eq!(events.get(2), Some(&e3));
}

#[test]
fn drain_into_respects_limit() {
    let mut ring = TraceRing::new(8);
    for i in 0..5u64 {
        let event = TraceEvent::RunSubmitted { run: RunId::new(i) };
        assert_eq!(ring.push(event), true);
    }
    let mut vec = Vec::new();
    ring.drain_into(2, &mut vec);
    assert_eq!(vec.len(), 2);
}

#[test]
fn drain_for_run_filters_by_run_id() {
    let mut ring = TraceRing::new(16);
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(1) }),
        true
    );
    assert_eq!(
        ring.push(TraceEvent::StepStarted {
            run: RunId::new(2),
            step: StepIdx::new(0)
        }),
        true
    );
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(2) }),
        true
    );
    assert_eq!(
        ring.push(TraceEvent::StepEnded {
            run: RunId::new(1),
            step: StepIdx::new(0)
        }),
        true
    );
    let events = ring.drain_for_run(RunId::new(2), 10);
    assert_eq!(events.len(), 2);
    assert_eq!(
        events.get(0),
        Some(&TraceEvent::StepStarted {
            run: RunId::new(2),
            step: StepIdx::new(0)
        })
    );
    assert_eq!(
        events.get(1),
        Some(&TraceEvent::RunSubmitted { run: RunId::new(2) })
    );
}

#[test]
fn drain_for_run_returns_empty_for_nonexistent_run() {
    let mut ring = TraceRing::new(8);
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(1) }),
        true
    );
    let events = ring.drain_for_run(RunId::new(99), 10);
    assert_eq!(events.len(), 0);
}

#[test]
fn drain_for_run_preserves_non_target_events() {
    let mut ring = TraceRing::new(8);
    let run_one_start = TraceEvent::RunSubmitted { run: RunId::new(1) };
    let run_two = TraceEvent::RunSubmitted { run: RunId::new(2) };
    let run_one_finish = TraceEvent::RunFinished { run: RunId::new(1) };
    assert_eq!(ring.push(run_one_start.clone()), true);
    assert_eq!(ring.push(run_two.clone()), true);
    assert_eq!(ring.push(run_one_finish.clone()), true);

    assert_eq!(ring.drain_for_run(RunId::new(2), 8), vec![run_two]);
    assert_eq!(ring.drain(), vec![run_one_start, run_one_finish]);
}

#[test]
fn trace_event_run_id_returns_correct_run_for_all_variants() {
    let run = RunId::new(42);
    let step = StepIdx::new(5);
    let slot = SlotIdx::new(3);
    assert_eq!(TraceEvent::StepStarted { run, step }.run_id(), run);
    assert_eq!(TraceEvent::StepEnded { run, step }.run_id(), run);
    assert_eq!(
        TraceEvent::SlotWritten {
            run,
            slot,
            value: vec![]
        }
        .run_id(),
        run
    );
    assert_eq!(TraceEvent::ActionScheduled { run, step }.run_id(), run);
    assert_eq!(TraceEvent::ActionCompleted { run, step }.run_id(), run);
    assert_eq!(TraceEvent::RunSubmitted { run }.run_id(), run);
    assert_eq!(TraceEvent::RunFinished { run }.run_id(), run);
    assert_eq!(TraceEvent::RunFailed { run }.run_id(), run);
    assert_eq!(TraceEvent::RunCancelled { run }.run_id(), run);
}

#[test]
fn trace_ring_push_then_drain_preserves_order() {
    let mut ring = TraceRing::new(8);
    let e1 = TraceEvent::RunSubmitted { run: RunId::new(1) };
    let e2 = TraceEvent::StepStarted {
        run: RunId::new(1),
        step: StepIdx::new(0),
    };
    let e3 = TraceEvent::StepEnded {
        run: RunId::new(1),
        step: StepIdx::new(0),
    };
    let e4 = TraceEvent::RunFinished { run: RunId::new(1) };
    assert_eq!(ring.push(e1.clone()), true);
    assert_eq!(ring.push(e2.clone()), true);
    assert_eq!(ring.push(e3.clone()), true);
    assert_eq!(ring.push(e4.clone()), true);
    let events = ring.drain();
    assert_eq!(events.len(), 4);
    assert_eq!(events.get(0), Some(&e1));
    assert_eq!(events.get(1), Some(&e2));
    assert_eq!(events.get(2), Some(&e3));
    assert_eq!(events.get(3), Some(&e4));
}

#[test]
fn trace_ring_dropped_increments_on_overflow() {
    let mut ring = TraceRing::new(2);
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(1) }),
        true
    );
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(2) }),
        true
    );
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(3) }),
        false
    );
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(4) }),
        false
    );
    assert_eq!(ring.dropped(), 2);
}

#[test]
fn trace_ring_drain_returns_empty_after_drain() {
    let mut ring = TraceRing::new(4);
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(1) }),
        true
    );
    let first = ring.drain();
    assert_eq!(first.len(), 1);
    let second = ring.drain();
    assert_eq!(second.len(), 0);
}

#[test]
fn trace_event_equality_same_variant_same_fields() {
    let e1 = TraceEvent::ActionScheduled {
        run: RunId::new(5),
        step: StepIdx::new(2),
    };
    let e2 = TraceEvent::ActionScheduled {
        run: RunId::new(5),
        step: StepIdx::new(2),
    };
    assert_eq!(e1, e2);
}

#[test]
fn trace_event_equality_differs_for_different_fields() {
    let e1 = TraceEvent::RunSubmitted { run: RunId::new(1) };
    let e2 = TraceEvent::RunSubmitted { run: RunId::new(2) };
    assert_ne!(e1, e2);
}

#[test]
fn trace_event_clone_preserves_all_fields() {
    let original = TraceEvent::ActionCompleted {
        run: RunId::new(10),
        step: StepIdx::new(3),
    };
    let cloned = original.clone();
    assert_eq!(cloned, original);
}

#[test]
fn trace_ring_drain_into_appends_to_existing_vec() {
    let mut ring = TraceRing::new(4);
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(1) }),
        true
    );
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(2) }),
        true
    );
    let mut vec = vec![TraceEvent::RunSubmitted { run: RunId::new(0) }];
    ring.drain_into(10, &mut vec);
    assert_eq!(vec.len(), 3);
    assert_eq!(
        vec.get(0),
        Some(&TraceEvent::RunSubmitted { run: RunId::new(0) })
    );
    assert_eq!(
        vec.get(1),
        Some(&TraceEvent::RunSubmitted { run: RunId::new(1) })
    );
    assert_eq!(
        vec.get(2),
        Some(&TraceEvent::RunSubmitted { run: RunId::new(2) })
    );
}

#[test]
fn trace_ring_new_capacity_is_correct() {
    let ring = TraceRing::new(16);
    assert_eq!(ring.capacity(), 16);
}

#[test]
fn trace_ring_dropped_starts_at_zero() {
    let ring = TraceRing::new(4);
    assert_eq!(ring.dropped(), 0);
}

#[test]
fn trace_ring_push_many_events() {
    let mut ring = TraceRing::new(10);
    let mut all_ok = true;
    for i in 0..8u64 {
        if !ring.push(TraceEvent::RunSubmitted { run: RunId::new(i) }) {
            all_ok = false;
        }
    }
    assert_eq!(all_ok, true);
    assert_eq!(ring.dropped(), 0);
    let events = ring.drain();
    assert_eq!(events.len(), 8);
}

#[test]
fn trace_ring_drain_for_run_empty_ring_returns_empty() {
    let mut ring = TraceRing::new(8);
    let events = ring.drain_for_run(RunId::new(1), 10);
    assert_eq!(events.len(), 0);
}

#[test]
fn trace_ring_drain_into_with_zero_limit() {
    let mut ring = TraceRing::new(8);
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(1) }),
        true
    );
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(2) }),
        true
    );
    let mut vec = Vec::new();
    ring.drain_into(0, &mut vec);
    assert_eq!(vec.len(), 0);
}

#[test]
fn trace_event_run_id_all_variants() {
    let run = RunId::new(42);
    let step = StepIdx::new(1);
    let slot = SlotIdx::new(2);
    assert_eq!(TraceEvent::StepStarted { run, step }.run_id(), run);
    assert_eq!(TraceEvent::StepEnded { run, step }.run_id(), run);
    assert_eq!(
        TraceEvent::SlotWritten {
            run,
            slot,
            value: vec![]
        }
        .run_id(),
        run
    );
    assert_eq!(TraceEvent::ActionScheduled { run, step }.run_id(), run);
    assert_eq!(TraceEvent::ActionCompleted { run, step }.run_id(), run);
    assert_eq!(TraceEvent::RunSubmitted { run }.run_id(), run);
    assert_eq!(TraceEvent::RunFinished { run }.run_id(), run);
    assert_eq!(TraceEvent::RunFailed { run }.run_id(), run);
    assert_eq!(TraceEvent::RunCancelled { run }.run_id(), run);
}

#[test]
fn trace_event_equality_step_started() {
    let e1 = TraceEvent::StepStarted {
        run: RunId::new(1),
        step: StepIdx::new(0),
    };
    let e2 = TraceEvent::StepStarted {
        run: RunId::new(1),
        step: StepIdx::new(0),
    };
    assert_eq!(e1, e2);
}

#[test]
fn trace_event_equality_step_ended_differs_step() {
    let e1 = TraceEvent::StepEnded {
        run: RunId::new(1),
        step: StepIdx::new(0),
    };
    let e2 = TraceEvent::StepEnded {
        run: RunId::new(1),
        step: StepIdx::new(1),
    };
    assert_ne!(e1, e2);
}

#[test]
fn trace_event_equality_slot_written() {
    let e1 = TraceEvent::SlotWritten {
        run: RunId::new(3),
        slot: SlotIdx::new(5),
        value: vec![],
    };
    let e2 = TraceEvent::SlotWritten {
        run: RunId::new(3),
        slot: SlotIdx::new(5),
        value: vec![],
    };
    assert_eq!(e1, e2);
}

#[test]
fn trace_event_equality_run_finished() {
    let e1 = TraceEvent::RunFinished { run: RunId::new(7) };
    let e2 = TraceEvent::RunFinished { run: RunId::new(7) };
    assert_eq!(e1, e2);
}

#[test]
fn trace_event_equality_run_failed_differs_run() {
    let e1 = TraceEvent::RunFailed { run: RunId::new(1) };
    let e2 = TraceEvent::RunFailed { run: RunId::new(2) };
    assert_ne!(e1, e2);
}

#[test]
fn trace_event_equality_run_cancelled() {
    let e1 = TraceEvent::RunCancelled { run: RunId::new(7) };
    let e2 = TraceEvent::RunCancelled { run: RunId::new(7) };
    assert_eq!(e1, e2);
}

#[test]
fn trace_event_different_variants_not_equal() {
    let run = RunId::new(1);
    let e1 = TraceEvent::RunSubmitted { run };
    let e2 = TraceEvent::RunFinished { run };
    assert_ne!(e1, e2);
}

#[test]
fn trace_ring_push_returns_false_at_capacity_boundary() {
    let mut ring = TraceRing::new(3);
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(1) }),
        true
    );
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(2) }),
        true
    );
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(3) }),
        true
    );
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(4) }),
        false
    );
    assert_eq!(ring.dropped(), 1);
}

#[test]
fn trace_ring_drain_for_run_filters_correctly() {
    let mut ring = TraceRing::new(8);
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(1) }),
        true
    );
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(2) }),
        true
    );
    assert_eq!(
        ring.push(TraceEvent::RunFinished { run: RunId::new(1) }),
        true
    );
    let events = ring.drain_for_run(RunId::new(1), 10);
    assert_eq!(events.len(), 2);
    assert_eq!(
        events.get(0),
        Some(&TraceEvent::RunSubmitted { run: RunId::new(1) })
    );
    assert_eq!(
        events.get(1),
        Some(&TraceEvent::RunFinished { run: RunId::new(1) })
    );
}

#[test]
fn trace_ring_drain_for_run_respects_limit() {
    let mut ring = TraceRing::new(10);
    for i in 0..5u64 {
        assert_eq!(
            ring.push(TraceEvent::StepStarted {
                run: RunId::new(1),
                step: StepIdx::new(i as u16)
            }),
            true
        );
    }
    let events = ring.drain_for_run(RunId::new(1), 3);
    assert_eq!(events.len(), 3);
}

#[test]
fn trace_ring_at_exact_capacity_accepts_all_events_without_drops() {
    let mut ring = TraceRing::new(64);
    for i in 0..64u64 {
        assert_eq!(
            ring.push(TraceEvent::RunSubmitted { run: RunId::new(i) }),
            true
        );
    }
    assert_eq!(ring.dropped(), 0);
    let events = ring.drain();
    assert_eq!(events.len(), 64);
}

#[test]
fn trace_ring_overflow_counts_dropped_events_without_silent_loss() {
    let mut ring = TraceRing::new(4);
    for i in 0..10u64 {
        if i < 4 {
            assert!(ring.push(TraceEvent::RunSubmitted { run: RunId::new(i) }));
        } else {
            assert!(!ring.push(TraceEvent::RunSubmitted { run: RunId::new(i) }));
        }
    }
    assert_eq!(ring.dropped(), 6);
    let events = ring.drain();
    assert_eq!(events.len(), 4);
}

#[test]
fn trace_ring_capacity_one_accepts_one_rejects_second() {
    let mut ring = TraceRing::new(1);
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(1) }),
        true
    );
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(2) }),
        false
    );
    assert_eq!(ring.dropped(), 1);
    let events = ring.drain();
    assert_eq!(events.len(), 1);
    assert_eq!(
        events.first(),
        Some(&TraceEvent::RunSubmitted { run: RunId::new(1) })
    );
}

#[test]
fn trace_ring_history_keeps_the_newest_events_while_nobody_drains() {
    let mut ring = TraceRing::new(3);
    for i in 0..5u64 {
        if i < 3 {
            assert!(ring.push(TraceEvent::RunFinished { run: RunId::new(i) }));
        } else {
            assert!(!ring.push(TraceEvent::RunFinished { run: RunId::new(i) }));
        }
    }
    assert_eq!(ring.dropped(), 2);
    for i in 0..5u64 {
        let run = RunId::new(i);
        let kept = usize::from(i >= 2);
        assert_eq!(ring.snapshot_for_run(run, 10).len(), kept, "run {i}");
        let numbers: Vec<u64> = ring.numbered(run).iter().map(|(n, _)| *n).collect();
        assert_eq!(numbers, vec![i; kept], "run {i}");
    }
    assert_eq!(ring.drain().len(), 3);
}

#[test]
fn trace_ring_history_evicts_when_drained_and_refilled() {
    let mut ring = TraceRing::new(2);
    assert_eq!(
        ring.push(TraceEvent::RunFinished { run: RunId::new(0) }),
        true
    );
    assert_eq!(
        ring.push(TraceEvent::RunFinished { run: RunId::new(1) }),
        true
    );
    assert_eq!(ring.drain().len(), 2);
    assert_eq!(
        ring.push(TraceEvent::RunFinished { run: RunId::new(2) }),
        true
    );
    assert_eq!(
        ring.push(TraceEvent::RunFinished { run: RunId::new(3) }),
        true
    );
    let snap_0 = ring.snapshot_for_run(RunId::new(0), 10);
    let snap_2 = ring.snapshot_for_run(RunId::new(2), 10);
    assert_eq!(snap_0.len(), 0);
    assert_eq!(snap_2.len(), 1);
}

#[test]
fn trace_ring_drain_for_run_with_zero_limit_returns_empty_without_consuming() {
    let mut ring = TraceRing::new(8);
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(1) }),
        true
    );
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(2) }),
        true
    );
    let events = ring.drain_for_run(RunId::new(1), 0);
    assert_eq!(events.len(), 0);
    let remaining = ring.drain();
    assert_eq!(remaining.len(), 2);
}

#[test]
fn trace_ring_fill_drain_fill_drain_alternating_preserves_data() {
    let mut ring = TraceRing::new(4);
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(1) }),
        true
    );
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(2) }),
        true
    );
    let first = ring.drain();
    assert_eq!(first.len(), 2);
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(3) }),
        true
    );
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(4) }),
        true
    );
    let second = ring.drain();
    assert_eq!(second.len(), 2);
    assert_eq!(
        second.get(0),
        Some(&TraceEvent::RunSubmitted { run: RunId::new(3) })
    );
    assert_eq!(
        second.get(1),
        Some(&TraceEvent::RunSubmitted { run: RunId::new(4) })
    );
}

#[test]
fn trace_ring_snapshot_for_run_with_limit_one_returns_at_most_one() {
    let mut ring = TraceRing::new(10);
    for i in 0..5u64 {
        assert_eq!(
            ring.push(TraceEvent::StepStarted {
                run: RunId::new(1),
                step: StepIdx::new(i as u16)
            }),
            true
        );
    }
    let events = ring.snapshot_for_run(RunId::new(1), 1);
    assert_eq!(events.len(), 1);
}

#[test]
fn trace_ring_drain_into_with_limit_exceeding_ring_returns_all() {
    let mut ring = TraceRing::new(8);
    for i in 0..3u64 {
        assert_eq!(
            ring.push(TraceEvent::RunSubmitted { run: RunId::new(i) }),
            true
        );
    }
    let mut vec = Vec::new();
    ring.drain_into(100, &mut vec);
    assert_eq!(vec.len(), 3);
}

#[test]
fn trace_ring_history_survives_ring_drain() {
    let mut ring = TraceRing::new(8);
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(1) }),
        true
    );
    assert_eq!(
        ring.push(TraceEvent::RunSubmitted { run: RunId::new(2) }),
        true
    );
    assert_eq!(ring.drain().len(), 2);
    let snap = ring.snapshot_for_run(RunId::new(1), 10);
    assert_eq!(snap.len(), 1);
    assert_eq!(
        snap.get(0),
        Some(&TraceEvent::RunSubmitted { run: RunId::new(1) })
    );
}

#[test]
fn trace_ring_action_failed_event_carries_correct_code() {
    let mut ring = TraceRing::new(8);
    let event = TraceEvent::ActionFailed {
        run: RunId::new(42),
        step: StepIdx::new(3),
        code: ActionFailureCode::Timeout,
    };
    assert_eq!(ring.push(event.clone()), true);
    let events = ring.drain();
    assert_eq!(events.len(), 1);
    assert_eq!(events.get(0), Some(&event));
    if let Some(TraceEvent::ActionFailed { code, .. }) = events.get(0) {
        assert_eq!(*code, ActionFailureCode::Timeout);
    }
}

#[test]
fn adversarial_overflow() {
    let mut ring = TraceRing::new(1);
    let event1 = TraceEvent::RunSubmitted { run: RunId::new(1) };
    let event2 = TraceEvent::RunSubmitted { run: RunId::new(2) };

    let result1 = ring.push(event1);
    assert_eq!(result1, true, "first push must succeed");
    assert_eq!(ring.dropped(), 0, "no drops yet");

    let result2 = ring.push(event2);
    assert_eq!(result2, false, "push must return false when full");
    assert_eq!(
        ring.dropped(),
        1,
        "dropped counter increments atomically on overflow"
    );

    let events = ring.drain();
    assert_eq!(events.len(), 1);
    assert_eq!(
        events.first(),
        Some(&TraceEvent::RunSubmitted { run: RunId::new(1) }),
        "only the first event is retained after overflow"
    );
}

#[test]
fn fifo_ordering() {
    let mut ring = TraceRing::new(8);
    let e1 = TraceEvent::RunSubmitted { run: RunId::new(1) };
    let e2 = TraceEvent::StepStarted {
        run: RunId::new(1),
        step: StepIdx::new(0),
    };
    let e3 = TraceEvent::StepEnded {
        run: RunId::new(1),
        step: StepIdx::new(0),
    };
    let e4 = TraceEvent::RunFinished { run: RunId::new(1) };

    assert_eq!(ring.push(e1.clone()), true);
    assert_eq!(ring.push(e2.clone()), true);
    assert_eq!(ring.push(e3.clone()), true);
    assert_eq!(ring.push(e4.clone()), true);

    let events = ring.drain();
    assert_eq!(events.len(), 4, "all 4 events are drained");
    assert_eq!(events.get(0), Some(&e1), "e1 is first (earliest)");
    assert_eq!(events.get(1), Some(&e2), "e2 is second");
    assert_eq!(events.get(2), Some(&e3), "e3 is third");
    assert_eq!(events.get(3), Some(&e4), "e4 is fourth (latest)");
}

#[cfg(miri)]
#[test]
fn miri_trace_operations_no_ub() {
    let mut ring = TraceRing::new(8);

    assert!(ring.push(TraceEvent::RunSubmitted { run: RunId::new(1) }));
    assert!(ring.push(TraceEvent::StepStarted {
        run: RunId::new(1),
        step: StepIdx::new(0)
    }));
    assert!(ring.push(TraceEvent::ActionCompleted {
        run: RunId::new(1),
        step: StepIdx::new(0)
    }));

    let events = ring.drain();
    assert_eq!(events.len(), 3, "all pushed events are drained");
    assert_eq!(ring.pending_len(), 0, "drain empties pending events");

    let snap = ring.snapshot_for_run(RunId::new(1), 10);
    assert_eq!(snap, events, "snapshot retains drained event history");

    assert!(ring.push(TraceEvent::RunFinished { run: RunId::new(2) }));
    assert!(ring.has_terminal_event_for_run(RunId::new(2)));
    assert!(!ring.has_terminal_event_for_run(RunId::new(99)));
}

#[test]
fn trace_ring_has_terminal_event_for_run_cancelled() {
    let mut ring = TraceRing::new(8);
    assert!(ring.push(TraceEvent::RunCancelled { run: RunId::new(3) }));

    let result = ring.has_terminal_event_for_run(RunId::new(3));

    assert!(
        result,
        "has_terminal_event_for_run must return true for RunCancelled"
    );
}

#[test]
fn trace_ring_has_terminal_event_for_run_failed() {
    let mut ring = TraceRing::new(8);
    assert!(ring.push(TraceEvent::RunFailed { run: RunId::new(4) }));

    let result = ring.has_terminal_event_for_run(RunId::new(4));

    assert!(
        result,
        "has_terminal_event_for_run must return true for RunFailed"
    );
}

#[test]
fn trace_ring_has_terminal_event_returns_false_when_only_non_terminal_events() {
    let mut ring = TraceRing::new(8);
    assert!(ring.push(TraceEvent::StepStarted {
        run: RunId::new(5),
        step: StepIdx::new(0)
    }));
    assert!(ring.push(TraceEvent::StepEnded {
        run: RunId::new(5),
        step: StepIdx::new(0)
    }));
    assert!(ring.push(TraceEvent::ActionCompleted {
        run: RunId::new(5),
        step: StepIdx::new(0)
    }));

    let result = ring.has_terminal_event_for_run(RunId::new(5));

    assert!(
        !result,
        "has_terminal_event_for_run must return false when only non-terminal events"
    );
}

#[test]
fn trace_event_is_terminal_for_run_run_cancelled_is_terminal() {
    let run = RunId::new(7);
    assert!(
        TraceEvent::RunCancelled { run }.is_terminal_for_run(run),
        "RunCancelled must be terminal for matching run"
    );
    assert!(
        !TraceEvent::RunCancelled { run }.is_terminal_for_run(RunId::new(99)),
        "RunCancelled must not be terminal for non-matching run"
    );
}

#[test]
fn trace_event_is_terminal_for_run_run_failed_is_terminal() {
    let run = RunId::new(8);
    assert!(
        TraceEvent::RunFailed { run }.is_terminal_for_run(run),
        "RunFailed must be terminal for matching run"
    );
    assert!(
        !TraceEvent::RunFailed { run }.is_terminal_for_run(RunId::new(99)),
        "RunFailed must not be terminal for non-matching run"
    );
}

#[test]
fn trace_event_is_terminal_for_run_run_finished_is_terminal() {
    let run = RunId::new(9);
    assert!(
        TraceEvent::RunFinished { run }.is_terminal_for_run(run),
        "RunFinished must be terminal for matching run"
    );
    assert!(
        !TraceEvent::RunFinished { run }.is_terminal_for_run(RunId::new(99)),
        "RunFinished must not be terminal for non-matching run"
    );
}

#[test]
fn trace_event_is_terminal_for_run_non_terminal_variants_return_false() {
    let run = RunId::new(10);
    let step = StepIdx::new(0);
    let slot = SlotIdx::new(0);
    let code = ActionFailureCode::Timeout;

    assert!(
        !TraceEvent::StepStarted { run, step }.is_terminal_for_run(run),
        "StepStarted is not terminal"
    );
    assert!(
        !TraceEvent::StepEnded { run, step }.is_terminal_for_run(run),
        "StepEnded is not terminal"
    );
    assert!(
        !TraceEvent::SlotWritten {
            run,
            slot,
            value: vec![]
        }
        .is_terminal_for_run(run),
        "SlotWritten is not terminal"
    );
    assert!(
        !TraceEvent::ActionScheduled { run, step }.is_terminal_for_run(run),
        "ActionScheduled is not terminal"
    );
    assert!(
        !TraceEvent::ActionCompleted { run, step }.is_terminal_for_run(run),
        "ActionCompleted is not terminal"
    );
    assert!(
        !TraceEvent::ActionFailed { run, step, code }.is_terminal_for_run(run),
        "ActionFailed is not terminal"
    );
    assert!(
        !TraceEvent::AskAnswered { run, step, slot }.is_terminal_for_run(run),
        "AskAnswered is not terminal"
    );
    assert!(
        !TraceEvent::RunSubmitted { run }.is_terminal_for_run(run),
        "RunSubmitted is not terminal"
    );
}

#[test]
fn trace_ring_fill_drain_refill_preserves_newest_events() {
    let mut ring = TraceRing::new(3);
    for i in 0..3u64 {
        assert!(ring.push(TraceEvent::RunFinished { run: RunId::new(i) }));
    }
    let first = ring.drain();
    assert_eq!(first.len(), 3, "first drain returns 3 events");

    for i in 3..6u64 {
        assert!(ring.push(TraceEvent::RunFinished { run: RunId::new(i) }));
    }

    let second = ring.drain();
    assert_eq!(
        second.len(),
        3,
        "second drain returns 3 events after refill"
    );
    assert_eq!(
        second.get(0),
        Some(&TraceEvent::RunFinished { run: RunId::new(3) }),
        "second drain first event is run 3"
    );
    assert_eq!(
        second.get(2),
        Some(&TraceEvent::RunFinished { run: RunId::new(5) }),
        "second drain last event is run 5"
    );
}

#[test]
fn trace_ring_fill_pct_f32_f64_bit_exact_for_powers_of_two() {
    let max_cap: usize = 1_048_576;
    let mut cap: usize = 1;
    while cap <= max_cap {
        assert_eq!(
            cap.count_ones(),
            1,
            "internal: cap={cap} should be a power of two"
        );
        for len in 0..=cap {
            let f32_pct = (len as f32) / (cap as f32) * 100.0_f32;
            let f64_pct = ((len as f64) / (cap as f64) * 100.0_f64) as f32;
            assert_eq!(
                f32_pct.to_bits(),
                f64_pct.to_bits(),
                "RA-003 power-of-two no-op violated at len={len}, cap={cap}: \
                 f32 path bits {:#x}, f64-then-f32 path bits {:#x}",
                f32_pct.to_bits(),
                f64_pct.to_bits(),
            );
        }
        cap = match cap.checked_mul(2) {
            Some(next) if next <= max_cap => next,
            _ => break,
        };
    }
}

#[test]
fn trace_ring_fill_pct_f32_f64_within_one_ulp_for_general_caps() {
    let max_cap: usize = 1_048_576;
    let mut cap: usize = 1;
    while cap <= max_cap {
        let sample_lens: [usize; 5] = [0, cap / 4, cap / 2, (cap * 3) / 4, cap];
        for &len in sample_lens.iter() {
            let f32_pct = (len as f32) / (cap as f32) * 100.0_f32;
            let f64_pct = ((len as f64) / (cap as f64) * 100.0_f64) as f32;
            let f32_bits = f32_pct.to_bits() as i64;
            let f64_bits = f64_pct.to_bits() as i64;
            let ulp_diff = (f32_bits - f64_bits).abs();
            assert!(
                ulp_diff <= 1,
                "RA-003 1-ULP bound violated at len={len}, cap={cap}: \
                 f32 path bits {:#x}, f64-then-f32 path bits {:#x}, \
                 ULP diff = {ulp_diff}",
                f32_pct.to_bits(),
                f64_pct.to_bits(),
            );
        }
        cap += 1;
    }
}

#[test]
fn trace_ring_fill_pct_boundary_values_are_bit_exact() {
    let max_cap: usize = 1_048_576;
    for cap in 1..=max_cap {
        let f32_empty = (0_usize as f32) / (cap as f32) * 100.0_f32;
        let f64_empty = ((0_usize as f64) / (cap as f64) * 100.0_f64) as f32;
        assert_eq!(
            f32_empty.to_bits(),
            f64_empty.to_bits(),
            "RA-003 empty-ring no-op violated at cap={cap}: \
             f32 path bits {:#x}, f64-then-f32 path bits {:#x}",
            f32_empty.to_bits(),
            f64_empty.to_bits(),
        );
        let f32_full = (cap as f32) / (cap as f32) * 100.0_f32;
        let f64_full = ((cap as f64) / (cap as f64) * 100.0_f64) as f32;
        assert_eq!(
            f32_full.to_bits(),
            f64_full.to_bits(),
            "RA-003 full-ring no-op violated at cap={cap}: \
             f32 path bits {:#x}, f64-then-f32 path bits {:#x}",
            f32_full.to_bits(),
            f64_full.to_bits(),
        );
    }
}

#[test]
fn trace_capacity_layout_boundary_is_checked_without_allocation()
-> proptest::test_runner::TestCaseResult {
    let maximum = usize::try_from(isize::MAX)? / std::mem::size_of::<TraceEvent>();
    proptest::prop_assert_eq!(super::validate_trace_capacity(maximum), Ok(()));
    let overflow = maximum.checked_add(1).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("trace layout boundary must have a successor")
    })?;
    proptest::prop_assert_eq!(
        overflow.checked_mul(2),
        Some(overflow.saturating_add(overflow))
    );
    proptest::prop_assert_eq!(
        super::validate_trace_capacity(overflow),
        Err(crate::RuntimeError::TraceCapacityOverflow {
            requested: overflow
        })
    );
    Ok(())
}

#[test]
fn trace_ring_new_zero_clamps_to_one_and_drains_cleanly() {
    let mut ring = TraceRing::new(0);
    assert_eq!(ring.capacity(), 1);
    let event = TraceEvent::RunSubmitted { run: RunId::new(1) };
    assert!(ring.push(event.clone()));
    assert!(!ring.push(TraceEvent::RunSubmitted { run: RunId::new(2) }));
    assert_eq!(ring.dropped(), 1);
    assert_eq!(ring.drain(), vec![event]);
    assert!(ring.pending_is_empty());
}

#[test]
fn drain_for_run_keeps_excess_matches_in_order_with_peers() {
    let mut ring = TraceRing::new(4);
    let run = RunId::new(1);
    let peer = RunId::new(2);
    let first = TraceEvent::RunSubmitted { run };
    let last = TraceEvent::RunFinished { run };
    let before = TraceEvent::RunSubmitted { run: peer };
    let after = TraceEvent::RunFinished { run: peer };
    for event in [&before, &first, &last, &after] {
        assert!(ring.push(event.clone()));
    }
    assert_eq!(ring.drain_for_run(run, 1), vec![first]);
    assert_eq!(ring.drain(), vec![before, last, after]);
    assert_eq!(ring.dropped(), 0);
}
