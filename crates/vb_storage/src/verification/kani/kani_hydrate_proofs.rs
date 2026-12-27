#![forbid(unsafe_code)]

use vb_core::{RunId, StepIdx, WorkflowDigest};

use crate::EventSeq;

use crate::JournalEvent;
use crate::recovery::hydrate::{
    hydrate_dimensions_positive, hydrate_events_preconditions, hydrate_snapshot_tail_has_evidence,
    hydrate_snapshot_tail_preconditions, hydrate_snapshot_tail_run_matches,
    hydrate_snapshot_tail_seq_after_snapshot,
};
use crate::recovery::types::RunSnapshot;

fn empty_snapshot(run: RunId, seq: EventSeq) -> RunSnapshot {
    RunSnapshot {
        run,
        seq,
        workflow: WorkflowDigest::from_bytes([0u8; 32]),
        slots: Vec::new(),
        taint: Vec::new(),
    }
}

fn snapshot_with_slots(run: RunId, seq: EventSeq) -> RunSnapshot {
    RunSnapshot {
        run,
        seq,
        workflow: WorkflowDigest::from_bytes([0u8; 32]),
        slots: vec![0u8],
        taint: vec![0u8],
    }
}

fn step_started(run: RunId, seq: EventSeq, step: StepIdx, attempt: u16) -> JournalEvent {
    JournalEvent::StepStarted {
        run,
        seq,
        step,
        attempt,
    }
}

#[kani::proof]
fn kani_events_preconditions_non_empty() {
    let run: RunId = kani::any();
    let step_idx = StepIdx::new(0);

    let event1 = JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(0),
        step: step_idx,
        attempt: 1,
    };
    let event2 = JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(1),
        step: step_idx,
        attempt: 1,
    };

    let events = &[event1, event2];

    let result = hydrate_events_preconditions(events);
    kani::assert(result, "non-empty events must satisfy preconditions");
}

#[kani::proof]
fn kani_events_preconditions_empty() {
    let events: &[JournalEvent] = &[];

    let result = hydrate_events_preconditions(events);
    kani::assert(!result, "empty events must not satisfy preconditions");
}

#[kani::proof]
fn kani_dimensions_positive_accepts_positive() {
    let step_count = kani::any::<u16>().max(1);
    let slot_count = kani::any::<u16>().max(1);

    let result = hydrate_dimensions_positive(step_count, slot_count);
    kani::assert(result, "positive dimensions must be accepted");
}

#[kani::proof]
fn kani_dimensions_positive_rejects_zero_step() {
    let step_count = 0u16;
    let slot_count = kani::any::<u16>().max(1);

    let result = hydrate_dimensions_positive(step_count, slot_count);
    kani::assert(!result, "zero step_count must be rejected");
}

#[kani::proof]
fn kani_dimensions_positive_rejects_zero_slot() {
    let step_count = kani::any::<u16>().max(1);
    let slot_count = 0u16;

    let result = hydrate_dimensions_positive(step_count, slot_count);
    kani::assert(!result, "zero slot_count must be rejected");
}

#[kani::proof]
fn kani_dimensions_positive_rejects_both_zero() {
    let step_count = 0u16;
    let slot_count = 0u16;

    let result = hydrate_dimensions_positive(step_count, slot_count);
    kani::assert(!result, "both zero must be rejected");
}

#[kani::proof]
fn kani_has_evidence_tail_non_empty() {
    let run: RunId = kani::any();
    let step_idx = StepIdx::new(0);

    let event1 = step_started(run, EventSeq::new(1), step_idx, 1);
    let event2 = step_started(run, EventSeq::new(2), step_idx, 1);

    let snapshot = empty_snapshot(run, EventSeq::new(0));
    let events = &[event1, event2];

    let result = hydrate_snapshot_tail_has_evidence(&snapshot, events);
    kani::assert(result, "non-empty tail satisfies has_evidence");
}

#[kani::proof]
fn kani_has_evidence_slots_non_empty() {
    let run: RunId = kani::any();
    let snapshot = snapshot_with_slots(run, EventSeq::new(0));
    let events: &[JournalEvent] = &[];

    let result = hydrate_snapshot_tail_has_evidence(&snapshot, events);
    kani::assert(result, "non-empty slots satisfies has_evidence");
}

#[kani::proof]
fn kani_has_evidence_all_empty() {
    let run: RunId = kani::any();
    let snapshot = empty_snapshot(run, EventSeq::new(0));
    let events: &[JournalEvent] = &[];

    let result = hydrate_snapshot_tail_has_evidence(&snapshot, events);
    kani::assert(!result, "all empty must not satisfy has_evidence");
}

#[kani::proof]
fn kani_run_matches_true() {
    let run: RunId = kani::any();
    let step_idx = StepIdx::new(0);

    let event1 = step_started(run, EventSeq::new(1), step_idx, 1);
    let event2 = step_started(run, EventSeq::new(2), step_idx, 1);

    let snapshot = empty_snapshot(run, EventSeq::new(5));
    let events = &[event1, event2];

    let result = hydrate_snapshot_tail_run_matches(&snapshot, events, run);
    kani::assert(result, "matching run_id must return true");
}

#[kani::proof]
fn kani_run_matches_snapshot_differs() {
    let run_a: RunId = kani::any();
    let run_b: RunId = kani::any();
    if run_a == run_b {
        return;
    }
    let step_idx = StepIdx::new(0);

    let event1 = step_started(run_a, EventSeq::new(1), step_idx, 1);
    let event2 = step_started(run_a, EventSeq::new(2), step_idx, 1);

    let snapshot = empty_snapshot(run_b, EventSeq::new(0));
    let events = &[event1, event2];

    let result = hydrate_snapshot_tail_run_matches(&snapshot, events, run_a);
    kani::assert(!result, "snapshot run mismatch must return false");
}

#[kani::proof]
fn kani_run_matches_event_differs() {
    let run_a: RunId = kani::any();
    let run_b: RunId = kani::any();
    if run_a == run_b {
        return;
    }
    let step_idx = StepIdx::new(0);

    let event1 = step_started(kani::any(), EventSeq::new(1), step_idx, 1);
    let event2 = step_started(run_b, EventSeq::new(2), step_idx, 1);

    let snapshot = empty_snapshot(run_a, EventSeq::new(0));
    let events = &[event1, event2];

    let result = hydrate_snapshot_tail_run_matches(&snapshot, events, run_a);
    kani::assert(!result, "event run mismatch must return false");
}

#[kani::proof]
fn kani_seq_after_true() {
    let run = kani::any();
    let prior = kani::any();
    let first = kani::any();
    let second = kani::any();
    let snapshot = empty_snapshot(run, EventSeq::new(prior));
    let events = [
        step_started(run, EventSeq::new(first), StepIdx::ZERO, 1),
        step_started(run, EventSeq::new(second), StepIdx::ZERO, 1),
    ];
    assert_eq!(
        hydrate_snapshot_tail_seq_after_snapshot(&snapshot, &events),
        first > prior && second > prior
    );
}

#[kani::proof]
fn kani_seq_after_false_before() {
    let run: RunId = kani::any();
    let step_idx = StepIdx::new(0);
    let snapshot_seq = EventSeq::new(10);

    let event1 = step_started(run, EventSeq::new(5), step_idx, 1);
    let event2 = step_started(run, EventSeq::new(7), step_idx, 1);

    let snapshot = empty_snapshot(run, snapshot_seq);
    let events = &[event1, event2];

    let result = hydrate_snapshot_tail_seq_after_snapshot(&snapshot, events);
    kani::assert(!result, "seq before snapshot must return false");
}

#[kani::proof]
fn kani_seq_after_false_equal() {
    let run: RunId = kani::any();
    let step_idx = StepIdx::new(0);
    let snapshot_seq = EventSeq::new(5);

    let event1 = step_started(run, EventSeq::new(5), step_idx, 1);
    let event2 = step_started(run, EventSeq::new(6), step_idx, 1);

    let snapshot = empty_snapshot(run, snapshot_seq);
    let events = &[event1, event2];

    let result = hydrate_snapshot_tail_seq_after_snapshot(&snapshot, events);
    kani::assert(!result, "seq equal to snapshot must return false");
}

#[kani::proof]
fn kani_preconditions_all_met() {
    let run: RunId = kani::any();
    let step_idx = StepIdx::new(0);
    let snapshot_seq = EventSeq::new(5);

    let event1 = step_started(run, EventSeq::new(6), step_idx, 1);
    let event2 = step_started(run, EventSeq::new(7), step_idx, 1);

    let snapshot = snapshot_with_slots(run, snapshot_seq);
    let events = &[event1, event2];

    let result = hydrate_snapshot_tail_preconditions(&snapshot, events, run);
    kani::assert(result, "all conditions met must return true");
}

#[kani::proof]
fn kani_preconditions_false_run_mismatch() {
    let run_a: RunId = kani::any();
    let run_b: RunId = kani::any();
    if run_a == run_b {
        return;
    }
    let step_idx = StepIdx::new(0);
    let snapshot_seq = EventSeq::new(5);

    let event1 = step_started(run_a, EventSeq::new(6), step_idx, 1);

    let snapshot = snapshot_with_slots(run_a, snapshot_seq);
    let events = &[event1];

    let result = hydrate_snapshot_tail_preconditions(&snapshot, events, run_b);
    kani::assert(!result, "run mismatch must cause preconditions false");
}
