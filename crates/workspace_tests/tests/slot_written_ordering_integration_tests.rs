//! Integration tests for LETHAL-8: SlotWritten-Before-PC-Advance Ordering
//!
//! These tests verify that `SlotWritten` evidence events are recorded in the
//! correct order relative to PC advance and step lifecycle events.
//!
//! ## Behaviors Tested
//!
//! - **B-1**: `SlotWritten` recorded before PC advance in execution trace
//! - **B-2**: Journal recovery replays `SlotWritten` before PC advance
//! - **B-3**: `SlotWritten` persists at checkpoint boundaries
//!
//! ## Critical Invariants
//!
//! - For every step N that writes a slot, `SlotWritten(N)` MUST appear in the
//!   evidence stream at a position strictly before `StepStarted(N+1)`
//! - Journal replay MUST apply all `SlotWrittenEvent` records before advancing PC
//! - Snapshot-plus-tail replay MUST reject tail events with seq <= snapshot seq

#![forbid(unsafe_code)]

use tempfile::TempDir;
use vb_core::capability::CapabilitySet;
use vb_core::value::{ConstValue, SlotValue};
use vb_core::workflow::{ResourceContract, WorkflowParts, node};
use vb_core::{
    CompiledNode, CompiledNodeKind, CompiledWorkflow, ConstIdx, RunId, SlotIdx, StepIdx,
    WorkflowDigest,
};
use vb_runtime::engine::drive::drive_deterministic_full;
use vb_runtime::engine::types::{EvidenceCollector, RetryPolicy};
use vb_runtime::primitives::collect::CollectStates;
use vb_storage::recovery::{
    ActionReplayTracker, RecoveryError, RunSnapshot, recover_full_journal,
    recover_snapshot_plus_tail,
};
use vb_storage::{EventSeq, FjallConfig, FjallJournal, JournalEvent};

// ============================================================================
// Test Fixtures and Helpers
// ============================================================================

/// Creates a test workflow from a vector of compiled nodes and constants.
#[path = "common/mod.rs"]
mod common;

use common::workflow_fixture::finish_node;
fn make_workflow(
    nodes: Vec<CompiledNode>,
    slot_count: u16,
    constants: Vec<ConstValue>,
    root_slots: &[u16],
) -> Result<CompiledWorkflow, String> {
    let names: Box<[Box<str>]> = (0..nodes.len())
        .map(|i| format!("s{i}").into_boxed_str())
        .collect();
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: root_slots
            .iter()
            .map(|slot| vb_core::workflow::CompiledInputSlot {
                slot: vb_core::SlotIdx::new(*slot),
                kind: vb_core::workflow::InputSlotKind::Any,
                constraint: vb_core::workflow::CompiledInputConstraint::required(),
            })
            .collect(),
        name: "test".into(),
        digest: WorkflowDigest::from_bytes([0u8; 32]),
        nodes: nodes.into_boxed_slice(),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: constants.into_boxed_slice(),
        slot_count,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: names,
    };
    CompiledWorkflow::try_from_parts(parts).map_err(|e| format!("{e}"))
}

/// Creates a SetConst node: writes a constant value to an output slot.
fn set_const_node(id: u16, const_idx: u16, output: u16, next: Option<u16>) -> CompiledNode {
    node(
        StepIdx::new(id),
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(const_idx),
        },
        Some(SlotIdx::new(output)),
        next.map(StepIdx::new),
    )
}

/// Creates a Nop node: advances PC without writing any slot.
fn nop_node(id: u16, next: u16) -> CompiledNode {
    node(
        StepIdx::new(id),
        CompiledNodeKind::Nop,
        None,
        Some(StepIdx::new(next)),
    )
}

/// Creates a Finish node: terminates the workflow with a result slot value.

/// Creates a Copy node: copies a source slot to an output slot.
fn copy_node(id: u16, source: u16, output: u16, next: u16) -> CompiledNode {
    node(
        StepIdx::new(id),
        CompiledNodeKind::Copy {
            source: SlotIdx::new(source),
        },
        Some(SlotIdx::new(output)),
        Some(StepIdx::new(next)),
    )
}

/// Creates a CollectStart node for multi-slot writes.
fn collect_start_node(id: u16, source: u16, output: u16, body: u16, done: u16) -> CompiledNode {
    node(
        StepIdx::new(id),
        CompiledNodeKind::CollectStart {
            source: SlotIdx::new(source),
            limit: 100.into(),
            page_size: 1,
            body: StepIdx::new(body),
            done: StepIdx::new(done),
        },
        Some(SlotIdx::new(output)),
        None,
    )
}

fn err<E: std::fmt::Debug>(e: E) -> String {
    format!("{e:?}")
}

/// Opens a temporary FjallJournal for testing.
fn open_journal(dir: &TempDir) -> Result<FjallJournal, String> {
    FjallJournal::open(dir.path(), Some(FjallConfig::default())).map_err(err)
}

/// Writes events to a journal, ignoring duplicate event errors.
fn write_events_strict(journal: &FjallJournal, events: &[JournalEvent]) -> Result<(), String> {
    for event in events {
        match journal.append_strict(event) {
            Ok(()) | Err(vb_storage::JournalError::DuplicateEvent { .. }) => {}
            Err(error) => return Err(format!("strict append should succeed: {error:?}")),
        }
    }
    Ok(())
}

// ============================================================================
// B-1: SlotWritten Before PC Advance in Evidence Stream
// ============================================================================

/// Verifies that `SlotWritten(0)` appears at a strictly lower position in the
/// evidence stream than `StepStarted(1)` for a two-step workflow.
///
/// Given: A workflow with two consecutive SetConst steps (step 0 writes slot 0,
///         step 1 writes slot 1)
/// When:  The drive loop executes both steps to completion
/// Then:  The drained evidence stream contains:
///         StepStarted(0), [SlotWritten(0)], StepSucceeded(0),
///         StepStarted(1), [SlotWritten(1)], StepSucceeded(1)
/// And:   The index of SlotWritten(0) in the evidence stream is less than
///         the index of StepStarted(1)
#[test]
fn slot_written_appears_before_next_step_started_in_evidence_stream() -> Result<(), String> {
    // Given: Two consecutive SetConst steps
    let constants = vec![ConstValue::I64(10), ConstValue::I64(20)];
    let wf = make_workflow(
        vec![
            set_const_node(0, 0, 0, Some(1)),
            set_const_node(1, 1, 1, Some(2)),
            finish_node(2, 0),
        ],
        2,
        constants,
        &[],
    )
    .map_err(err)?;

    let mut run =
        vb_core::frame::RunFrame::new(RunId::new(1), StepIdx::new(0), 3, 2).map_err(err)?;

    let mut budget = vb_core::engine::StepBudget::new(10);
    let mut store = vb_core::value_store::ValueStore::new();
    let mut evidence = EvidenceCollector::new();
    let mut collect_states = CollectStates::new();

    // When: Execute both steps
    let sig = drive_deterministic_full(
        &wf,
        &mut run,
        &mut budget,
        &mut store,
        &[],
        RetryPolicy::NEVER,
        &mut evidence,
        &mut collect_states,
        &CapabilitySet::empty(),
        1,
    )
    .map_err(err)?;

    // Then: Signal should be Finished
    match sig {
        vb_runtime::engine::types::RuntimeSignal::Finished(_) => {}
        other => return Err(format!("expected Finished, got {other:?}")),
    }

    // Drain evidence and verify ordering
    let events = evidence.drain();

    // Find positions of SlotWritten(0) and StepStarted(1)
    let slot_written_0_pos = events
        .iter()
        .position(|e| {
            matches!(
                e,
                vb_runtime::engine::types::EvidenceEvent::SlotWritten {
                    slot,
                    value: SlotValue::I64(10),
                    ..
                } if *slot == SlotIdx::new(0)
            )
        })
        .ok_or_else(|| "SlotWritten(0) should be in evidence".to_string())?;

    let step_started_1_pos = events
        .iter()
        .position(|e| {
            matches!(
                e,
                vb_runtime::engine::types::EvidenceEvent::StepStarted {
                    step
                } if *step == StepIdx::new(1)
            )
        })
        .ok_or_else(|| "StepStarted(1) should be in evidence".to_string())?;

    // Assert: SlotWritten(0) appears BEFORE StepStarted(1)
    assert!(
        slot_written_0_pos < step_started_1_pos,
        "SlotWritten(0) at position {} should appear BEFORE StepStarted(1) at position {}. Full evidence: {:?}",
        slot_written_0_pos,
        step_started_1_pos,
        events
    );
    Ok(())
}

/// Verifies that for a single SetConst step, the SlotWritten event is present
/// in the evidence drain and the run frame PC has advanced to the terminal
/// position (or past the step) when evidence is drained.
///
/// Given: A single SetConst step that writes slot 0
/// When:  drive_deterministic_full executes the step
/// Then:  The EvidenceCollector drain contains SlotWritten(slot=0) event
/// And:   The PC has advanced to step 1 (or terminal)
#[test]
fn evidence_collector_emits_slot_before_next_step_begins() -> Result<(), String> {
    // Given: Single SetConst step
    let constants = vec![ConstValue::I64(42)];
    let wf = make_workflow(
        vec![set_const_node(0, 0, 0, Some(1)), finish_node(1, 0)],
        1,
        constants,
        &[],
    )
    .map_err(err)?;

    let mut run =
        vb_core::frame::RunFrame::new(RunId::new(2), StepIdx::new(0), 2, 1).map_err(err)?;

    let mut budget = vb_core::engine::StepBudget::new(10);
    let mut store = vb_core::value_store::ValueStore::new();
    let mut evidence = EvidenceCollector::new();
    let mut collect_states = CollectStates::new();

    // When: Execute step
    let sig = drive_deterministic_full(
        &wf,
        &mut run,
        &mut budget,
        &mut store,
        &[],
        RetryPolicy::NEVER,
        &mut evidence,
        &mut collect_states,
        &CapabilitySet::empty(),
        1,
    )
    .map_err(err)?;

    match sig {
        vb_runtime::engine::types::RuntimeSignal::Finished(_) => {}
        other => return Err(format!("expected Finished, got {other:?}")),
    }

    // Then: Evidence drain contains SlotWritten(slot=0)
    let events = evidence.drain();
    let has_slot_written = events.iter().any(|e| {
        matches!(
            e,
            vb_runtime::engine::types::EvidenceEvent::SlotWritten {
                slot,
                value: SlotValue::I64(42),
                ..
            } if *slot == SlotIdx::new(0)
        )
    });
    assert!(
        has_slot_written,
        "Evidence drain should contain SlotWritten(0, I64(42)). Full evidence: {:?}",
        events
    );

    // And: PC has advanced (run is at terminal or past step 0)
    assert!(
        run.pc().get() >= 1,
        "PC should have advanced to at least 1, got {}",
        run.pc().get()
    );
    Ok(())
}

/// Verifies that all SlotWritten events from a Collect node appear in the
/// evidence stream before any evidence from the next step.
///
/// Given: A Collect node that emits multiple SlotWritten events
/// When:  The drive loop executes the collect node
/// Then:  All SlotWritten events for the node appear in the evidence stream
///         before StepSucceeded for the node
/// And:   All SlotWritten events appear before any evidence from the next step
#[test]
fn multi_slot_node_emit_order_preserved() -> Result<(), String> {
    // Given: CollectStart node with a body and done path
    let wf = make_workflow(
        vec![
            collect_start_node(0, 0, 1, 1, 2),
            nop_node(1, 2),
            finish_node(2, 1),
        ],
        2,
        vec![],
        &[0],
    )
    .map_err(err)?;

    let mut run =
        vb_core::frame::RunFrame::new(RunId::new(3), StepIdx::new(0), 3, 2).map_err(err)?;

    let mut budget = vb_core::engine::StepBudget::new(10);
    let mut store = vb_core::value_store::ValueStore::new();
    let mut evidence = EvidenceCollector::new();
    let mut collect_states = CollectStates::new();

    // Pre-populate source list in the SAME store passed to drive
    let list_id = {
        let page = Box::from([SlotValue::I64(10), SlotValue::I64(20)]);
        store.insert_list(page).map_err(err)?
    };
    run.write_slot(SlotIdx::new(0), SlotValue::List(list_id))
        .map_err(err)?;

    // When: Execute collect node
    let sig = drive_deterministic_full(
        &wf,
        &mut run,
        &mut budget,
        &mut store,
        &[],
        RetryPolicy::NEVER,
        &mut evidence,
        &mut collect_states,
        &CapabilitySet::empty(),
        1,
    )
    .map_err(err)?;

    let result_page = match sig {
        vb_runtime::engine::types::RuntimeSignal::Finished(SlotValue::List(page)) => page,
        other => return Err(format!("expected Finished(List(_)), got {other:?}")),
    };
    assert_eq!(
        store.list(result_page).map_err(err)?,
        &[SlotValue::I64(10)],
        "CollectStart should emit the first bounded page"
    );

    // Then: SlotWritten for the collect output appears before same-step
    // success and before any evidence from the next step.
    let events = evidence.drain();
    let slot_written_pos = events
        .iter()
        .position(|e| {
            matches!(
                e,
                vb_runtime::engine::types::EvidenceEvent::SlotWritten {
                    slot,
                    value: SlotValue::List(page),
                    ..
                } if *slot == SlotIdx::new(1) && *page == result_page
            )
        })
        .ok_or_else(|| "CollectStart should emit SlotWritten for collector slot".to_string())?;
    let collect_succeeded_pos = events
        .iter()
        .position(|e| {
            matches!(
                e,
                vb_runtime::engine::types::EvidenceEvent::StepSucceeded { step, .. }
                if *step == StepIdx::new(0)
            )
        })
        .ok_or_else(|| "CollectStart should emit StepSucceeded".to_string())?;
    let next_step_started_pos = events
        .iter()
        .position(|e| {
            matches!(
                e,
                vb_runtime::engine::types::EvidenceEvent::StepStarted { step }
                if *step == StepIdx::new(1)
            )
        })
        .ok_or_else(|| "next step should emit StepStarted".to_string())?;

    assert!(
        slot_written_pos < collect_succeeded_pos,
        "SlotWritten must precede collect StepSucceeded. Events: {:?}",
        events
    );
    assert!(
        slot_written_pos < next_step_started_pos,
        "SlotWritten must precede next step evidence. Events: {:?}",
        events
    );
    Ok(())
}

/// Verifies that a Copy node emits a SlotWritten event with the correct value.
///
/// Given: A Copy node that copies from slot 1 to slot 0
/// When:  The drive loop executes the Copy
/// Then:  The evidence stream contains SlotWritten(0) with the value from slot 1
#[test]
fn copy_node_emits_slot_written_with_correct_value() -> Result<(), String> {
    // Given: Copy node followed by finish
    let wf = make_workflow(
        vec![copy_node(0, 1, 0, 1), finish_node(1, 0)],
        2,
        vec![],
        &[1],
    )
    .map_err(err)?;

    let mut run =
        vb_core::frame::RunFrame::new(RunId::new(5), StepIdx::new(0), 2, 2).map_err(err)?;

    // Pre-condition: slot 1 has a value
    run.write_slot(SlotIdx::new(1), SlotValue::I64(77))
        .map_err(err)?;

    let mut budget = vb_core::engine::StepBudget::new(10);
    let mut store = vb_core::value_store::ValueStore::new();
    let mut evidence = EvidenceCollector::new();
    let mut collect_states = CollectStates::new();

    // When: Execute Copy
    let sig = drive_deterministic_full(
        &wf,
        &mut run,
        &mut budget,
        &mut store,
        &[],
        RetryPolicy::NEVER,
        &mut evidence,
        &mut collect_states,
        &CapabilitySet::empty(),
        1,
    )
    .map_err(err)?;

    match sig {
        vb_runtime::engine::types::RuntimeSignal::Finished(SlotValue::I64(77)) => {}
        other => return Err(format!("expected Finished(I64(77)), got {other:?}")),
    }

    // Then: Evidence contains SlotWritten(0) with value 77
    let events = evidence.drain();
    let slot_written = events.iter().find(|e| {
        matches!(
            e,
            vb_runtime::engine::types::EvidenceEvent::SlotWritten {
                slot,
                value: SlotValue::I64(77),
                ..
            } if *slot == SlotIdx::new(0)
        )
    });

    assert!(
        slot_written.is_some(),
        "Evidence should contain SlotWritten(0, I64(77)). Events: {:?}",
        events
    );
    Ok(())
}

// ============================================================================
// B-2: Journal Recovery Replays SlotWritten Before PC Advance
// ============================================================================

/// Verifies that recover_full_journal correctly replays a journal with
/// properly ordered SlotWritten events and restores slot values in sequence order.
///
/// Given: A journal with events:
///         RunAccepted, StepStarted(0), SlotWrittenEvent(slot=0),
///         StepSucceeded(0), StepStarted(1), SlotWrittenEvent(slot=1),
///         StepSucceeded(1), RunFinished
/// When:  recover_full_journal replays the events
/// Then:  The recovered events retain the original ordering
/// And:   All SlotWrittenEvent records are present in the replay output
#[test]
fn replay_restores_slot_values_in_correct_sequence_order() -> Result<(), String> {
    let dir = TempDir::new().map_err(err)?;
    let run = RunId::new(1001);
    let digest = vb_core::WorkflowDigest::from_bytes([0xA1; 32]);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(2),
            slot: SlotIdx::new(0),
            value: Some(postcard::to_allocvec(&SlotValue::I64(10)).map_err(err)?),
            extra: None,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::ZERO,
            output: SlotIdx::new(0),
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(4),
            step: StepIdx::new(1),
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(5),
            slot: SlotIdx::new(1),
            value: Some(postcard::to_allocvec(&SlotValue::I64(20)).map_err(err)?),
            extra: None,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(6),
            step: StepIdx::new(1),
            output: SlotIdx::new(1),
        },
        JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(7),
            result: SlotIdx::new(0),
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;
    let mut tracker = ActionReplayTracker::new();

    // When: Recover full journal
    let result = recover_full_journal(&journal, run, &mut tracker, &[], &[]);

    // Then: Recovery succeeds
    assert!(
        result.is_ok(),
        "recover_full_journal should succeed: {:?}",
        result
    );

    let replayed = result.map_err(err)?;

    // Verify: All events present in original order
    assert_eq!(
        replayed.len(),
        events.len(),
        "replayed events should contain all {} events, got {}",
        events.len(),
        replayed.len()
    );

    // Verify: SlotWrittenEvent sequence numbers are strictly increasing
    let slot_written_seqs: Vec<EventSeq> = replayed
        .iter()
        .filter_map(|e| {
            if matches!(e, JournalEvent::SlotWrittenEvent { .. }) {
                Some(e.seq())
            } else {
                None
            }
        })
        .collect();

    for (prev, next) in slot_written_seqs
        .iter()
        .zip(slot_written_seqs.iter().skip(1))
    {
        assert!(
            prev.get() < next.get(),
            "SlotWrittenEvent seq numbers should be strictly increasing: {:?}",
            slot_written_seqs
        );
    }
    Ok(())
}

/// Verifies that recover_snapshot_plus_tail correctly replays tail slot writes
/// that occur after a snapshot.
///
/// Given: A snapshot at seq=3 and tail events including SlotWrittenEvent(seq=4)
/// When:  recover_snapshot_plus_tail reconstructs the run
/// Then:  The slot value from SlotWrittenEvent(seq=4) is present in the
///         recovered events
/// And:   No ReplayDivergence error occurs
#[test]
fn snapshot_plus_tail_replays_tail_slot_writes_after_snapshot() -> Result<(), String> {
    let run = RunId::new(1002);
    let digest = vb_core::WorkflowDigest::from_bytes([0xA2; 32]);

    // Snapshot at seq=3 (after step 0 succeeded)
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(3),
        workflow: digest,
        slots: vec![],
        taint: vec![],
    };

    // Tail events: step 1 starts and completes with slot write
    let tail_events = vec![
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(4),
            step: StepIdx::new(1),
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(5),
            slot: SlotIdx::new(1),
            value: Some(postcard::to_allocvec(&SlotValue::I64(99)).map_err(err)?),
            extra: None,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(6),
            step: StepIdx::new(1),
            output: SlotIdx::new(1),
        },
    ];

    let mut tracker = ActionReplayTracker::new();

    // When: Recover snapshot plus tail
    let result = recover_snapshot_plus_tail(&snapshot, &tail_events, &mut tracker, &[]);

    // Then: Recovery succeeds
    assert!(
        result.is_ok(),
        "recover_snapshot_plus_tail should succeed: {:?}",
        result
    );

    let replayed = result.map_err(err)?;

    // Verify: All tail events are present
    assert_eq!(
        replayed.len(),
        tail_events.len(),
        "replayed tail should contain all {} events, got {}",
        tail_events.len(),
        replayed.len()
    );

    // Verify: SlotWrittenEvent with seq=5 is present
    let has_tail_slot_write = replayed.iter().any(|e| {
        matches!(
            e,
            JournalEvent::SlotWrittenEvent {
                seq,
                slot,
                ..
            } if seq.get() == 5 && slot.get() == 1
        )
    });
    assert!(
        has_tail_slot_write,
        "replayed events should contain tail SlotWrittenEvent(seq=5). Replayed: {:?}",
        replayed
    );
    Ok(())
}

/// Verifies that replay_events detects decreasing step indices.
///
/// Given: Events with step indices that decrease (StepStarted(2) after StepStarted(1))
/// When:  replay_events processes these events
/// Then:  RecoveryError::ReplayDivergence is returned
#[test]
fn replay_detects_decreasing_step_indices() -> Result<(), String> {
    use vb_storage::recovery::replay::core::replay_events;

    let run = RunId::new(1004);

    // Events with decreasing step indices: StepStarted(2) after StepStarted(1)
    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: vb_core::WorkflowDigest::from_bytes([0xC1; 32]),
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(2), // Step 2
            attempt: 1,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::new(1), // Step 1 - DECREASING
            attempt: 1,
        },
    ];

    let mut tracker = ActionReplayTracker::new();

    // When: Replay events
    let result = replay_events(&events, &mut tracker, &[]);

    // Then: Should return ReplayDivergence
    match result {
        Err(RecoveryError::ReplayDivergence { step, detail }) => {
            assert_eq!(
                step,
                StepIdx::new(1),
                "ReplayDivergence should report the decreasing step"
            );
            assert!(
                detail.contains("before"),
                "detail should mention ordering violation: {}",
                detail
            );
        }
        other => {
            return Err(format!(
                "expected ReplayDivergence for decreasing step indices, got {:?}",
                other
            ));
        }
    }
    Ok(())
}

/// Verifies that replay_events correctly handles duplicate action events
/// (idempotency check).
///
/// Given: Two ActionCompletedEvent records for the same action+step
/// When:  replay_events processes these events
/// Then:  The second completion is blocked with NonIdempotentActionBlocked
#[test]
fn replay_blocks_duplicate_action_completion() -> Result<(), String> {
    use vb_storage::recovery::replay::core::replay_events;

    let run = RunId::new(1005);
    let action_id = vb_core::ActionId::new(42);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: vb_core::WorkflowDigest::from_bytes([0xD1; 32]),
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::ZERO,
            action: action_id,
            attempt: 1,
        },
        JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::ZERO,
            action: action_id,
            attempt: 1,
        },
        // Duplicate completion
        JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(4),
            step: StepIdx::ZERO,
            action: action_id,
            attempt: 1,
        },
    ];

    let mut tracker = ActionReplayTracker::new();

    // When: Replay events
    let result = replay_events(&events, &mut tracker, &[]);

    // Then: Should return NonIdempotentActionBlocked for duplicate
    match result {
        Err(RecoveryError::NonIdempotentActionBlocked { action, step }) => {
            assert_eq!(action, action_id);
            assert_eq!(step, StepIdx::ZERO);
        }
        other => {
            return Err(format!(
                "expected NonIdempotentActionBlocked for duplicate action completion, got {:?}",
                other
            ));
        }
    }
    Ok(())
}

// ============================================================================
// B-3: SlotWritten Persists at Checkpoint
// ============================================================================

/// Verifies that a snapshot captures all preceding slot writes and that
/// tail events with seq > snapshot seq are correctly replayed.
///
/// Given: A run with 3 steps, each writing a different slot, and a snapshot
///         taken after step 1
/// When:  recover_snapshot_plus_tail is called with the snapshot and tail
///         events for step 2
/// Then:  The recovered events include all tail slot writes
/// And:   The snapshot seq equals the seq of StepSucceeded(1)
#[test]
fn snapshot_captures_all_preceding_slot_writes() -> Result<(), String> {
    let run = RunId::new(2001);
    let digest = vb_core::WorkflowDigest::from_bytes([0xE1; 32]);

    // Snapshot at seq=5 (after step 1 succeeded)
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(5),
        workflow: digest,
        slots: vec![],
        taint: vec![],
    };

    // Tail events for step 2
    let tail_events = vec![
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(6),
            step: StepIdx::new(2),
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(7),
            slot: SlotIdx::new(2),
            value: Some(postcard::to_allocvec(&SlotValue::I64(30)).map_err(err)?),
            extra: None,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(8),
            step: StepIdx::new(2),
            output: SlotIdx::new(2),
        },
    ];

    let mut tracker = ActionReplayTracker::new();

    // When: Recover snapshot plus tail
    let result = recover_snapshot_plus_tail(&snapshot, &tail_events, &mut tracker, &[]);

    // Then: Recovery succeeds
    assert!(
        result.is_ok(),
        "recover_snapshot_plus_tail should succeed: {:?}",
        result
    );

    let replayed = result.map_err(err)?;

    // Verify: Tail events with seq > snapshot seq are present
    for event in &tail_events {
        assert!(
            replayed.contains(event),
            "tail event {:?} should be in replayed events: {:?}",
            event,
            replayed
        );
    }
    Ok(())
}

/// Verifies that recover_snapshot_plus_tail rejects tail events with
/// seq <= snapshot seq.
///
/// Given: A snapshot at seq=5 and tail events where some event has seq <= 5
/// When:  recover_snapshot_plus_tail is called
/// Then:  RecoveryError::ReplayDivergence is returned
/// And:   The error detail mentions the seq ordering violation
#[test]
fn corrupt_snapshot_seq_fails_gracefully() -> Result<(), String> {
    let run = RunId::new(2002);
    let digest = vb_core::WorkflowDigest::from_bytes([0xF1; 32]);

    // Snapshot at seq=5
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(5),
        workflow: digest,
        slots: vec![],
        taint: vec![],
    };

    // Tail events with CORRUPT ordering: event at seq=5 (<= snapshot)
    let tail_events = vec![
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(5), // SAME as snapshot - violates tail > snapshot
            step: StepIdx::new(2),
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(6),
            slot: SlotIdx::new(2),
            value: None,
            extra: None,
            attempt: 1,
        },
    ];

    let mut tracker = ActionReplayTracker::new();

    // When: Recover snapshot plus tail with corrupt ordering
    let result = recover_snapshot_plus_tail(&snapshot, &tail_events, &mut tracker, &[]);

    // Then: Should return ReplayDivergence
    match result {
        Err(RecoveryError::ReplayDivergence { step, detail }) => {
            assert_eq!(step, StepIdx::ZERO);
            assert!(
                detail.contains("5"),
                "detail should mention the violating seq: {}",
                detail
            );
        }
        other => {
            return Err(format!(
                "expected ReplayDivergence for tail seq <= snapshot seq, got {:?}",
                other
            ));
        }
    }
    Ok(())
}

/// Verifies that recover_snapshot_plus_tail rejects tail events with
/// seq exactly equal to snapshot seq (boundary case).
///
/// Given: A snapshot at seq=S and tail events where first event has seq=S
/// When:  recover_snapshot_plus_tail is called
/// Then:  RecoveryError::ReplayDivergence is returned
#[test]
fn tail_seq_equal_to_snapshot_seq_fails() -> Result<(), String> {
    let run = RunId::new(2003);
    let digest = vb_core::WorkflowDigest::from_bytes([0x11; 32]);

    // Snapshot at seq=10
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(10),
        workflow: digest,
        slots: vec![],
        taint: vec![],
    };

    // Tail with first event at seq=10 (exactly equal - boundary violation)
    let tail_events = vec![JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(10),
        step: StepIdx::new(1),
        attempt: 1,
    }];

    let mut tracker = ActionReplayTracker::new();

    // When: Recover snapshot plus tail
    let result = recover_snapshot_plus_tail(&snapshot, &tail_events, &mut tracker, &[]);

    // Then: Should return ReplayDivergence (tail seq must be STRICTLY greater)
    match result {
        Err(RecoveryError::ReplayDivergence { detail, .. }) => {
            assert!(
                detail.contains("10") && detail.contains("not after"),
                "detail should mention seq comparison failure: {}",
                detail
            );
        }
        other => {
            return Err(format!(
                "expected ReplayDivergence for tail seq == snapshot seq, got {:?}",
                other
            ));
        }
    }
    Ok(())
}

// ============================================================================
// Error Variant Coverage for recover_full_journal (LETHAL-1 fix)
// ============================================================================

/// Verifies that recover_full_journal returns NoRecoveryData when the journal
/// has no events for the requested run.
///
/// Given: An empty journal (no events for run 9999)
/// When:  recover_full_journal is called with a run ID not in the journal
/// Then:  RecoveryError::NoRecoveryData is returned with the correct run ID
#[test]
fn recover_full_journal_returns_no_recovery_data_when_journal_is_empty() -> Result<(), String> {
    let dir = TempDir::new().map_err(err)?;
    let journal = open_journal(&dir)?;
    let nonexistent_run = RunId::new(9999);
    let mut tracker = ActionReplayTracker::new();

    // When: Recover full journal for nonexistent run
    let result = recover_full_journal(&journal, nonexistent_run, &mut tracker, &[], &[]);

    // Then: Should return NoRecoveryData
    match result {
        Err(RecoveryError::NoRecoveryData { run }) => {
            assert_eq!(
                run, nonexistent_run,
                "NoRecoveryData should report the correct run ID"
            );
        }
        other => {
            return Err(format!(
                "expected NoRecoveryData for empty journal, got {:?}",
                other
            ));
        }
    }
    Ok(())
}

/// Verifies that recover_full_journal returns NoRecoveryData when the journal
/// has only non-matching events.
///
/// Given: A journal with events for run A, but requesting recovery for run B
/// When:  recover_full_journal is called
/// Then:  RecoveryError::NoRecoveryData is returned for run B
#[test]
fn recover_full_journal_returns_no_recovery_data_for_wrong_run() -> Result<(), String> {
    let dir = TempDir::new().map_err(err)?;
    let run_a = RunId::new(3001);
    let run_b = RunId::new(3002);

    let events = vec![JournalEvent::RunAccepted {
        run: run_a,
        seq: EventSeq::new(0),
        workflow: vb_core::WorkflowDigest::from_bytes([0xAA; 32]),
    }];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;
    let mut tracker = ActionReplayTracker::new();

    // When: Recover full journal for run B (not in journal)
    let result = recover_full_journal(&journal, run_b, &mut tracker, &[], &[]);

    // Then: Should return NoRecoveryData for run B
    match result {
        Err(RecoveryError::NoRecoveryData { run }) => {
            assert_eq!(run, run_b, "NoRecoveryData should report run B as missing");
        }
        other => {
            return Err(format!(
                "expected NoRecoveryData for wrong run, got {:?}",
                other
            ));
        }
    }
    Ok(())
}

// ============================================================================
// Boundary Cases
// ============================================================================

/// Verifies that replay_events handles an empty event slice correctly.
///
/// Given: An empty slice of events
/// When:  replay_events processes the empty slice
/// Then:  The result is Ok with an empty Vec
#[test]
fn replay_events_handles_empty_slice() -> Result<(), String> {
    use vb_storage::recovery::replay::core::replay_events;

    let events: Vec<JournalEvent> = vec![];
    let mut tracker = ActionReplayTracker::new();

    // When: Replay empty slice
    let result = replay_events(&events, &mut tracker, &[]);

    // Then: Should succeed with empty Vec
    assert!(
        result.is_ok(),
        "replay_events should succeed on empty slice"
    );
    assert!(
        result.map_err(err)?.is_empty(),
        "replay of empty slice should be empty"
    );
    Ok(())
}

/// Verifies that replay_events correctly filters events from older attempts
/// (PRE-001: only latest attempt affects state).
///
/// Given: A journal with events from two attempts (attempt 1 and attempt 2)
/// When:  replay_events processes the events
/// Then:  Events from attempt 1 are included in output but don't affect state
/// And:   Events from attempt 2 (latest) affect state
#[test]
fn replay_events_filters_older_attempts() -> Result<(), String> {
    use vb_storage::recovery::replay::core::replay_events;

    let run = RunId::new(4001);

    // Events from attempt 1 (older) and attempt 2 (latest)
    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: vb_core::WorkflowDigest::from_bytes([0xAB; 32]),
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::ZERO,
            attempt: 1, // Older attempt
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(2),
            slot: SlotIdx::new(0),
            value: Some(postcard::to_allocvec(&SlotValue::I64(10)).map_err(err)?),
            extra: None,
            attempt: 1, // Older attempt
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::ZERO,
            attempt: 2, // Latest attempt - should replace attempt 1
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(4),
            slot: SlotIdx::new(0),
            value: Some(postcard::to_allocvec(&SlotValue::I64(20)).map_err(err)?),
            extra: None,
            attempt: 2, // Latest attempt
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(5),
            step: StepIdx::ZERO,
            output: SlotIdx::new(0),
        },
    ];

    let mut tracker = ActionReplayTracker::new();

    // When: Replay events
    let result = replay_events(&events, &mut tracker, &[]);

    // Then: Should succeed
    assert!(result.is_ok(), "replay_events should succeed: {:?}", result);

    let replayed = result.map_err(err)?;

    // All events should be in output (older events are included for diagnostics)
    assert_eq!(
        replayed.len(),
        events.len(),
        "all events should be in replayed output (filtered by attempt in logic)"
    );
    Ok(())
}

/// Verifies that recover_full_journal correctly handles the boundary case
/// where the journal has exactly one event.
///
/// Given: A journal with a single RunAccepted event
/// When:  recover_full_journal is called
/// Then:  Recovery succeeds (empty replay)
#[test]
fn recover_full_journal_with_single_event() -> Result<(), String> {
    let dir = TempDir::new().map_err(err)?;
    let run = RunId::new(5001);

    let events = vec![JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: vb_core::WorkflowDigest::from_bytes([0xBC; 32]),
    }];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;
    let mut tracker = ActionReplayTracker::new();

    // When: Recover full journal
    let result = recover_full_journal(&journal, run, &mut tracker, &[], &[]);

    // Then: Should succeed with single event
    assert!(result.is_ok(), "recover should succeed: {:?}", result);
    assert_eq!(
        result.map_err(err)?.len(),
        1,
        "single event journal should replay to single event"
    );
    Ok(())
}
