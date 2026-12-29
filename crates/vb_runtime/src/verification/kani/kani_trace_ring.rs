#![cfg(kani)]
#![forbid(unsafe_code)]

use std::mem::ManuallyDrop;

use vb_core::action::ActionFailureCode;
use vb_core::ids::{RunId, SlotIdx, StepIdx};

fn arbitrary_slot_value() -> Vec<u8> {
    kani::vec::any_vec::<u8, 8>()
}

impl kani::Arbitrary for crate::TraceEvent {
    fn any() -> Self {
        let run: RunId = kani::any();
        let variant_selector: u8 = kani::any();
        arbitrary_trace_event(run, variant_selector)
    }
}

fn arbitrary_trace_event(run: RunId, variant_selector: u8) -> crate::TraceEvent {
    let step: StepIdx = kani::any();
    let slot: SlotIdx = kani::any();
    let value: Vec<u8> = arbitrary_slot_value();
    match variant_selector % 12 {
        0 => crate::TraceEvent::StepStarted { run, step },
        1 => crate::TraceEvent::StepEnded { run, step },
        2 => crate::TraceEvent::SlotWritten { run, slot, value },
        3 => crate::TraceEvent::ActionScheduled { run, step },
        4 => crate::TraceEvent::ActionCompleted { run, step },
        5 => crate::TraceEvent::ActionFailed {
            run,
            step,
            code: ActionFailureCode::Timeout,
        },
        6 => crate::TraceEvent::AskAnswered { run, step, slot },
        7 => crate::TraceEvent::RunSubmitted { run },
        8 => crate::TraceEvent::RunFinished { run },
        9 => crate::TraceEvent::RunFailed { run },
        10 => crate::TraceEvent::RunCancelled { run },
        _ => crate::TraceEvent::RunKilled { run },
    }
}

// A refused terminal push still replaces the one retained history entry.
#[kani::proof]
#[kani::unwind(4)]
fn verify_zero_capacity_terminal_history() {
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

// Unlike the mixed-event sweep, successive submissions can repeat an owner.
#[kani::proof]
#[kani::unwind(4)]
fn verify_one_slot_repeated_submission_drops() {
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

// Eight pushes, at most eight history entries and eight payload bytes.
// Capacity reserves uninitialized storage. Count one extra exit check.
#[kani::proof]
#[kani::unwind(9)]
fn verify_trace_ring_bounds() {
    let capacity: usize = usize::from(kani::any::<u8>() % 65);
    let mut ring = crate::TraceRing::new(capacity);

    let steps: usize = usize::from(kani::any::<u8>() % 9);

    for i in 0..8 {
        if i >= steps {
            break;
        }

        let run = RunId::new(i as u64);
        let event = arbitrary_trace_event(run, i as u8);

        assert!(ring.push(event));
        assert_eq!(ring.pending_len(), 1);
        assert_eq!(ring.capacity(), capacity.max(1));
        assert!(ring.pending_len() <= ring.capacity());
        assert_eq!(ring.drain().len(), 1);
        assert_eq!(ring.pending_len(), 0);
    }
}

// Sixteen pushes, at most sixteen retained events and eight payload bytes.
// Capacity reserves uninitialized storage. Count one extra exit check.
#[kani::proof]
#[kani::unwind(17)]
fn verify_trace_ring_dropped_monotonic() {
    let capacity: usize = usize::from(kani::any::<u8>() % 65);
    let mut ring = crate::TraceRing::new(capacity);

    let initial_dropped = ring.dropped();

    assert_eq!(initial_dropped, 0);
    for i in 0..16 {
        let run = RunId::new(i as u64);
        let event = arbitrary_trace_event(run, i as u8);
        let before = ring.dropped();
        let accepted = ring.push(event);
        assert_eq!(accepted, i < capacity.max(1));
        assert_eq!(ring.dropped(), before + u64::from(!accepted));
    }

    let after_dropped = ring.dropped();

    assert!(after_dropped >= initial_dropped);

    assert_eq!(after_dropped, 16u64.saturating_sub(capacity.max(1) as u64));
}

// Four events can be inspected or restored, each with up to eight bytes.
// Capacity reserves uninitialized storage. Count one extra exit check.
#[kani::proof]
#[kani::unwind(9)]
fn verify_drain_for_run_correctness() {
    let capacity: usize = 4 + usize::from(kani::any::<u8>() % 13);
    let mut ring = crate::TraceRing::new(capacity);

    let target_run = RunId::new(42);

    let event_0: crate::TraceEvent = kani::any();
    let event_1 = crate::TraceEvent::StepStarted {
        run: target_run,
        step: kani::any(),
    };
    let event_2: crate::TraceEvent = kani::any();
    let event_3 = crate::TraceEvent::StepStarted {
        run: target_run,
        step: kani::any(),
    };
    let events = [event_0, event_1, event_2, event_3];

    let mut expected = 0;
    for event in &events {
        assert!(ring.push(event.clone()));
        if event.run_id() == target_run {
            expected += 1;
        }
    }
    let drained = ring.drain_for_run(target_run, 10);
    assert_eq!(drained.len(), expected);
    for event in &drained {
        assert_eq!(event.run_id(), target_run);
    }
    assert_eq!(ring.pending_len(), events.len() - expected);
    for event in ring.drain() {
        assert_ne!(event.run_id(), target_run);
    }
    assert_eq!(ring.dropped(), 0);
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
