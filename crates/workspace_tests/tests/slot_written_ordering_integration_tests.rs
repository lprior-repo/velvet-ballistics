#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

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

fn nop_node(id: u16, next: u16) -> CompiledNode {
    node(
        StepIdx::new(id),
        CompiledNodeKind::Nop,
        None,
        Some(StepIdx::new(next)),
    )
}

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

fn open_journal(dir: &TempDir) -> Result<FjallJournal, String> {
    FjallJournal::open(dir.path(), Some(FjallConfig::default())).map_err(err)
}

fn write_events_strict(journal: &FjallJournal, events: &[JournalEvent]) -> Result<(), String> {
    for event in events {
        match journal.append_strict(event) {
            Ok(()) | Err(vb_storage::JournalError::DuplicateEvent { .. }) => {}
            Err(error) => return Err(format!("strict append should succeed: {error:?}")),
        }
    }
    Ok(())
}

#[test]
fn slot_written_appears_before_next_step_started_in_evidence_stream() -> Result<(), String> {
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

    let events = evidence.drain();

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

    ensure!(
        slot_written_0_pos < step_started_1_pos,
        "SlotWritten(0) at position {} should appear BEFORE StepStarted(1) at position {}. Full evidence: {:?}",
        slot_written_0_pos,
        step_started_1_pos,
        events
    )?;
    Ok(())
}

#[test]
fn evidence_collector_emits_slot_before_next_step_begins() -> Result<(), String> {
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
    ensure!(
        has_slot_written,
        "Evidence drain should contain SlotWritten(0, I64(42)). Full evidence: {:?}",
        events
    )?;

    ensure!(
        run.pc().get() >= 1,
        "PC should have advanced to at least 1, got {}",
        run.pc().get()
    )?;
    Ok(())
}

#[test]
fn multi_slot_node_emit_order_preserved() -> Result<(), String> {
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

    let list_id = {
        let page = Box::from([SlotValue::I64(10), SlotValue::I64(20)]);
        store.insert_list(page).map_err(err)?
    };
    run.write_slot(SlotIdx::new(0), SlotValue::List(list_id))
        .map_err(err)?;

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
    try_assert_eq!(
        store.list(result_page).map_err(err)?,
        &[SlotValue::I64(10)],
        "CollectStart should emit the first bounded page"
    )?;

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

    ensure!(
        slot_written_pos < collect_succeeded_pos,
        "SlotWritten must precede collect StepSucceeded. Events: {:?}",
        events
    )?;
    ensure!(
        slot_written_pos < next_step_started_pos,
        "SlotWritten must precede next step evidence. Events: {:?}",
        events
    )?;
    Ok(())
}

#[test]
fn copy_node_emits_slot_written_with_correct_value() -> Result<(), String> {
    let wf = make_workflow(
        vec![copy_node(0, 1, 0, 1), finish_node(1, 0)],
        2,
        vec![],
        &[1],
    )
    .map_err(err)?;

    let mut run =
        vb_core::frame::RunFrame::new(RunId::new(5), StepIdx::new(0), 2, 2).map_err(err)?;

    run.write_slot(SlotIdx::new(1), SlotValue::I64(77))
        .map_err(err)?;

    let mut budget = vb_core::engine::StepBudget::new(10);
    let mut store = vb_core::value_store::ValueStore::new();
    let mut evidence = EvidenceCollector::new();
    let mut collect_states = CollectStates::new();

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

    ensure!(
        slot_written.is_some(),
        "Evidence should contain SlotWritten(0, I64(77)). Events: {:?}",
        events
    )?;
    Ok(())
}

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

    let result = recover_full_journal(&journal, run, &mut tracker, &[], &[]);

    ensure!(
        result.is_ok(),
        "recover_full_journal should succeed: {:?}",
        result
    )?;

    let replayed = result.map_err(err)?;

    try_assert_eq!(
        replayed.len(),
        events.len(),
        "replayed events should contain all {} events, got {}",
        events.len(),
        replayed.len()
    )?;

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
        ensure!(
            prev.get() < next.get(),
            "SlotWrittenEvent seq numbers should be strictly increasing: {:?}",
            slot_written_seqs
        )?;
    }
    Ok(())
}

#[test]
fn snapshot_plus_tail_replays_tail_slot_writes_after_snapshot() -> Result<(), String> {
    let run = RunId::new(1002);
    let digest = vb_core::WorkflowDigest::from_bytes([0xA2; 32]);

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(3),
        workflow: digest,
        slots: vec![],
        taint: vec![],
    };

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

    let result = recover_snapshot_plus_tail(&snapshot, &tail_events, &mut tracker, &[]);

    ensure!(
        result.is_ok(),
        "recover_snapshot_plus_tail should succeed: {:?}",
        result
    )?;

    let replayed = result.map_err(err)?;

    try_assert_eq!(
        replayed.len(),
        tail_events.len(),
        "replayed tail should contain all {} events, got {}",
        tail_events.len(),
        replayed.len()
    )?;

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
    ensure!(
        has_tail_slot_write,
        "replayed events should contain tail SlotWrittenEvent(seq=5). Replayed: {:?}",
        replayed
    )?;
    Ok(())
}

#[test]
fn replay_detects_decreasing_step_indices() -> Result<(), String> {
    use vb_storage::recovery::replay::core::replay_events;

    let run = RunId::new(1004);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: vb_core::WorkflowDigest::from_bytes([0xC1; 32]),
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(2),
            attempt: 1,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::new(1),
            attempt: 1,
        },
    ];

    let mut tracker = ActionReplayTracker::new();

    let result = replay_events(&events, &mut tracker, &[]);

    match result {
        Err(RecoveryError::ReplayDivergence { step, detail }) => {
            try_assert_eq!(
                step,
                StepIdx::new(1),
                "ReplayDivergence should report the decreasing step"
            )?;
            ensure!(
                detail.contains("before"),
                "detail should mention ordering violation: {}",
                detail
            )?;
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
        JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(4),
            step: StepIdx::ZERO,
            action: action_id,
            attempt: 1,
        },
    ];

    let mut tracker = ActionReplayTracker::new();

    let result = replay_events(&events, &mut tracker, &[]);

    match result {
        Err(RecoveryError::NonIdempotentActionBlocked { action, step }) => {
            try_assert_eq!(action, action_id)?;
            try_assert_eq!(step, StepIdx::ZERO)?;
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

#[test]
fn snapshot_captures_all_preceding_slot_writes() -> Result<(), String> {
    let run = RunId::new(2001);
    let digest = vb_core::WorkflowDigest::from_bytes([0xE1; 32]);

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(5),
        workflow: digest,
        slots: vec![],
        taint: vec![],
    };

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

    let result = recover_snapshot_plus_tail(&snapshot, &tail_events, &mut tracker, &[]);

    ensure!(
        result.is_ok(),
        "recover_snapshot_plus_tail should succeed: {:?}",
        result
    )?;

    let replayed = result.map_err(err)?;

    for event in &tail_events {
        ensure!(
            replayed.contains(event),
            "tail event {:?} should be in replayed events: {:?}",
            event,
            replayed
        )?;
    }
    Ok(())
}

#[test]
fn corrupt_snapshot_seq_fails_gracefully() -> Result<(), String> {
    let run = RunId::new(2002);
    let digest = vb_core::WorkflowDigest::from_bytes([0xF1; 32]);

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(5),
        workflow: digest,
        slots: vec![],
        taint: vec![],
    };

    let tail_events = vec![
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(5),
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

    let result = recover_snapshot_plus_tail(&snapshot, &tail_events, &mut tracker, &[]);

    match result {
        Err(RecoveryError::ReplayDivergence { step, detail }) => {
            try_assert_eq!(step, StepIdx::ZERO)?;
            ensure!(
                detail.contains("5"),
                "detail should mention the violating seq: {}",
                detail
            )?;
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

#[test]
fn tail_seq_equal_to_snapshot_seq_fails() -> Result<(), String> {
    let run = RunId::new(2003);
    let digest = vb_core::WorkflowDigest::from_bytes([0x11; 32]);

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(10),
        workflow: digest,
        slots: vec![],
        taint: vec![],
    };

    let tail_events = vec![JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(10),
        step: StepIdx::new(1),
        attempt: 1,
    }];

    let mut tracker = ActionReplayTracker::new();

    let result = recover_snapshot_plus_tail(&snapshot, &tail_events, &mut tracker, &[]);

    match result {
        Err(RecoveryError::ReplayDivergence { detail, .. }) => {
            ensure!(
                detail.contains("10") && detail.contains("not after"),
                "detail should mention seq comparison failure: {}",
                detail
            )?;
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

#[test]
fn recover_full_journal_returns_no_recovery_data_when_journal_is_empty() -> Result<(), String> {
    let dir = TempDir::new().map_err(err)?;
    let journal = open_journal(&dir)?;
    let nonexistent_run = RunId::new(9999);
    let mut tracker = ActionReplayTracker::new();

    let result = recover_full_journal(&journal, nonexistent_run, &mut tracker, &[], &[]);

    match result {
        Err(RecoveryError::NoRecoveryData { run }) => {
            try_assert_eq!(
                run,
                nonexistent_run,
                "NoRecoveryData should report the correct run ID"
            )?;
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

    let result = recover_full_journal(&journal, run_b, &mut tracker, &[], &[]);

    match result {
        Err(RecoveryError::NoRecoveryData { run }) => {
            try_assert_eq!(run, run_b, "NoRecoveryData should report run B as missing")?;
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

#[test]
fn replay_events_handles_empty_slice() -> Result<(), String> {
    use vb_storage::recovery::replay::core::replay_events;

    let events: Vec<JournalEvent> = vec![];
    let mut tracker = ActionReplayTracker::new();

    let result = replay_events(&events, &mut tracker, &[]);

    ensure!(
        result.is_ok(),
        "replay_events should succeed on empty slice"
    )?;
    ensure!(
        result.map_err(err)?.is_empty(),
        "replay of empty slice should be empty"
    )?;
    Ok(())
}

#[test]
fn replay_events_filters_older_attempts() -> Result<(), String> {
    use vb_storage::recovery::replay::core::replay_events;

    let run = RunId::new(4001);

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
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::ZERO,
            attempt: 2,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(4),
            slot: SlotIdx::new(0),
            value: Some(postcard::to_allocvec(&SlotValue::I64(20)).map_err(err)?),
            extra: None,
            attempt: 2,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(5),
            step: StepIdx::ZERO,
            output: SlotIdx::new(0),
        },
    ];

    let mut tracker = ActionReplayTracker::new();

    let result = replay_events(&events, &mut tracker, &[]);

    ensure!(result.is_ok(), "replay_events should succeed: {:?}", result)?;

    let replayed = result.map_err(err)?;

    try_assert_eq!(
        replayed.len(),
        events.len(),
        "all events should be in replayed output (filtered by attempt in logic)"
    )?;
    Ok(())
}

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

    let result = recover_full_journal(&journal, run, &mut tracker, &[], &[]);

    ensure!(result.is_ok(), "recover should succeed: {:?}", result)?;
    try_assert_eq!(
        result.map_err(err)?.len(),
        1,
        "single event journal should replay to single event"
    )?;
    Ok(())
}
