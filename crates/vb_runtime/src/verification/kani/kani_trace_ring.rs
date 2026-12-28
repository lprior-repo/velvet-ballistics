#![cfg(kani)]
#![forbid(unsafe_code)]

use std::mem::ManuallyDrop;

use vb_core::ids::{RunId, StepIdx};

// A zero request must still leave room for one pending event. A second
// push replaces the history entry, not the pending one.
#[kani::proof]
#[kani::unwind(4)]
fn verify_trace_ring_bounds() {
    let mut ring = ManuallyDrop::new(crate::TraceRing::new(0));
    let run = RunId::new(kani::any());
    assert_eq!(ring.capacity(), 1);
    assert_eq!(ring.pending_len(), 0);
    assert!(ring.push(crate::TraceEvent::RunSubmitted { run }));
    assert_eq!(ring.pending_len(), 1);
    assert!(!ring.push(crate::TraceEvent::RunFinished { run }));
    assert_eq!(ring.pending_len(), 1);
    assert_eq!(ring.history_len(), 1);
    assert!(ring.has_terminal_event_for_run(run));
}

// Fill one slot, then reject two pushes without draining.
#[kani::proof]
#[kani::unwind(4)]
fn verify_trace_ring_dropped_monotonic() {
    let mut ring = ManuallyDrop::new(crate::TraceRing::new(1));
    assert_eq!(ring.dropped(), 0);
    for i in 0..3 {
        let run = RunId::new(kani::any());
        let before = ring.dropped();
        let accepted = ring.push(crate::TraceEvent::RunSubmitted { run });
        assert_eq!(accepted, i == 0);
        assert_eq!(ring.dropped(), before + u64::from(!accepted));
    }
    assert_eq!(ring.dropped(), 2);
}

// With one slot left in the drain budget, a different run must leave it
// available and the first match must exhaust it. The queue restoration
// itself is checked by drain_for_run_preserves_non_target_events.
#[kani::proof]
fn verify_drain_for_run_correctness() {
    let target = RunId::new(kani::any());
    let limit: usize = kani::any();
    let other = crate::TraceEvent::RunSubmitted {
        run: RunId::new(!target.get()),
    };
    let event = crate::TraceEvent::RunFinished { run: target };
    let before = limit.saturating_sub(1);
    assert!(!crate::TraceRing::should_drain(
        &other, target, before, limit
    ));
    assert_eq!(
        crate::TraceRing::should_drain(&event, target, before, limit),
        limit != 0
    );
    assert!(!crate::TraceRing::should_drain(
        &event, target, limit, limit
    ));
}

// Requested capacities 0..=64 have three history-capacity equivalence classes
// for this event sequence: 0 and 1 retain one event, 2 retains two, and every
// value >=3 retains all three. `TraceRing::new` maps zero to one. Fixed-size
// proof cases cover the three distinct classes; the Rust regression checks all
// requested values 0..=64 and terminal eviction. No event has a payload.
#[inline(always)]
fn check_terminal_capacity(capacity: usize, retains_first_terminal: bool) {
    // The proof covers detection, not recursive destruction of history.
    let mut ring = ManuallyDrop::new(crate::TraceRing::new(capacity));
    assert_eq!(ring.capacity(), capacity.max(1));

    let target_run = RunId::new(7);
    let other_run = RunId::new(99);
    let terminal = crate::TraceEvent::RunFinished { run: target_run };
    assert!(ring.push(terminal));
    let _ = ring.push(crate::TraceEvent::StepStarted {
        run: target_run,
        step: StepIdx::new(0),
    });
    let _ = ring.push(crate::TraceEvent::RunSubmitted { run: other_run });

    assert_eq!(
        ring.has_terminal_event_for_run(target_run),
        retains_first_terminal
    );
    assert!(!ring.has_terminal_event_for_run(other_run));
}

#[kani::proof]
#[kani::unwind(5)]
fn verify_terminal_event_detection() {
    check_terminal_capacity(0, false);
}

#[kani::proof]
#[kani::unwind(5)]
fn verify_terminal_event_detection_capacity_two() {
    check_terminal_capacity(2, false);
}

#[kani::proof]
#[kani::unwind(5)]
fn verify_terminal_event_detection_capacity_three() {
    check_terminal_capacity(3, true);
}

#[kani::proof]
#[kani::unwind(3)]
fn verify_terminal_event_variants() {
    let run = RunId::new(kani::any());
    let empty = ManuallyDrop::new(crate::TraceRing::new(8));
    assert!(!empty.has_terminal_event_for_run(run));

    let mut failed = ManuallyDrop::new(crate::TraceRing::new(8));
    let _ = failed.push(crate::TraceEvent::RunFailed { run });
    assert!(failed.has_terminal_event_for_run(run));

    let mut cancelled = ManuallyDrop::new(crate::TraceRing::new(8));
    let _ = cancelled.push(crate::TraceEvent::RunCancelled { run });
    assert!(cancelled.has_terminal_event_for_run(run));
}
