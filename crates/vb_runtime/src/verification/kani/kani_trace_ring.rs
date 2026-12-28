#![cfg(kani)]
#![forbid(unsafe_code)]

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

// No ring receives more than three events. A capacity of three retains every
// event in the main case; the single-event cases need capacity one. The other
// trace-ring proofs cover arbitrary capacities. None has a byte payload.
#[kani::proof]
#[kani::unwind(4)]
fn verify_terminal_event_detection() {
    let mut ring = crate::TraceRing::new(3);

    let target_run = RunId::new(7);
    let other_run = RunId::new(99);

    let terminal = crate::TraceEvent::RunFinished { run: target_run };
    assert!(ring.push(terminal));

    let _ = ring.push(crate::TraceEvent::StepStarted {
        run: target_run,
        step: StepIdx::new(0),
    });
    let _ = ring.push(crate::TraceEvent::RunSubmitted { run: other_run });

    assert!(ring.has_terminal_event_for_run(target_run));

    assert!(!ring.has_terminal_event_for_run(other_run));

    let empty_ring = crate::TraceRing::new(1);
    assert!(!empty_ring.has_terminal_event_for_run(target_run));

    let mut ring2 = crate::TraceRing::new(1);
    let _ = ring2.push(crate::TraceEvent::RunFailed { run: target_run });
    assert!(ring2.has_terminal_event_for_run(target_run));

    let mut ring3 = crate::TraceRing::new(1);
    let _ = ring3.push(crate::TraceEvent::RunCancelled { run: target_run });
    assert!(ring3.has_terminal_event_for_run(target_run));
}
