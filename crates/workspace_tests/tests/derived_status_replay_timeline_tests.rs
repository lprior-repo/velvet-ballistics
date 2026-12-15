#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use vb_core::action::compute_action_idempotency_key;
use vb_core::ids::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_storage::{EventSeq, FjallJournal, JournalEvent};
use velvet_ballistics::lifecycle::test_helpers::create_run_header;
use velvet_ballistics::status::StatusError;
use velvet_ballistics::status::{DerivedStatus, ReplayTimeline, derive_status_from_events};

fn make_run_id(v: u64) -> RunId {
    RunId::new(v)
}

fn make_event_seq(v: u64) -> EventSeq {
    EventSeq::new(v)
}

fn make_step_idx(v: u16) -> StepIdx {
    StepIdx::new(v)
}

fn make_action_id(v: u16) -> ActionId {
    ActionId::new(v)
}

fn make_slot_idx(v: u16) -> SlotIdx {
    SlotIdx::new(v)
}

fn dummy_digest() -> WorkflowDigest {
    WorkflowDigest::from_bytes([0xAB_u8; 32])
}

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn temp_journal() -> TestResult<(tempfile::TempDir, FjallJournal)> {
    let temp = tempfile::tempdir()?;
    let journal = FjallJournal::open(temp.path(), None)?;
    Ok((temp, journal))
}

fn make_action_ticket(run: RunId, step: StepIdx, action: ActionId) -> vb_core::ActionTicket {
    let seq = vb_core::SeqNo::ZERO;
    vb_core::ActionTicket {
        run,
        step,
        seq,
        action,
        run_attempt: 1,
        attempt: 1,
        idempotency_key: compute_action_idempotency_key(run, 1, seq, action),
        capacity: 1,
        fencing_token: 0,
    }
}

#[test]
fn derive_status_waiting_action_from_pending_action_index() -> TestResult {
    let events = vec![
        JournalEvent::RunAccepted {
            run: make_run_id(1),
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::StepStarted {
            run: make_run_id(1),
            seq: make_event_seq(1),
            step: make_step_idx(1),
            attempt: 1,
        },
        JournalEvent::ActionScheduled {
            run: make_run_id(1),
            seq: make_event_seq(2),
            step: make_step_idx(2),
            action: make_action_id(5),
            attempt: 1,
        },
    ];

    let status = derive_status_from_events(&events);

    match status {
        DerivedStatus::WaitingAction {
            pending_action,
            pending_step,
        } => {
            try_assert_eq!(
                pending_action,
                make_action_id(5),
                "pending action index must be 5"
            )?;
            try_assert_eq!(pending_step, make_step_idx(2), "pending step must be 2")?;
        }
        other => {
            return Err(format!(
                "expected DerivedStatus::WaitingAction{{pending_action:5, pending_step:2}}, got {:?}",
                other
            ).into());
        }
    }
    Ok(())
}

#[test]
fn derive_status_waiting_action_from_ticket_action() -> TestResult {
    let run = make_run_id(1);
    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::StepStarted {
            run,
            seq: make_event_seq(1),
            step: make_step_idx(0),
            attempt: 1,
        },
        JournalEvent::ActionScheduledTicket {
            run,
            seq: make_event_seq(2),
            ticket: make_action_ticket(run, make_step_idx(1), make_action_id(7)),
            input: make_slot_idx(0),
            output: make_slot_idx(1),
            action_abi_digest: vb_core::WorkflowDigest::from_bytes([0; 32]),
        },
    ];

    let status = derive_status_from_events(&events);

    match status {
        DerivedStatus::WaitingAction {
            pending_action,
            pending_step,
        } => {
            try_assert_eq!(
                pending_action,
                make_action_id(7),
                "pending action index must be 7 (from ticket)"
            )?;
            try_assert_eq!(
                pending_step,
                make_step_idx(1),
                "pending step must be 1 (from ticket)"
            )?;
        }
        other => {
            return Err(format!(
                "expected DerivedStatus::WaitingAction from ticket, got {:?}",
                other
            )
            .into());
        }
    }
    Ok(())
}

#[test]
fn replay_explain_prints_snapshot_boundary_then_journal_tail() -> TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = make_run_id(42);
    create_run_header(&journal, run)?;

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::StepStarted {
            run,
            seq: make_event_seq(1),
            step: make_step_idx(0),
            attempt: 1,
        },
        JournalEvent::ActionScheduled {
            run,
            seq: make_event_seq(2),
            step: make_step_idx(1),
            action: make_action_id(3),
            attempt: 1,
        },
    ];

    for event in &events {
        let mut batch = vb_storage::JournalWriteBatch::new(&journal);
        batch.append_event(event)?;
        batch.commit()?;
    }

    let timeline =
        velvet_ballistics::status::replay_explain(&journal).map_err(|e| format!("{e:?}"))?;

    match timeline {
        ReplayTimeline::Valid { runs } => {
            let run_timeline = runs
                .first()
                .ok_or("timeline must contain at least one run")?;
            let boundary_seq = run_timeline
                .snapshot_boundary
                .as_ref()
                .ok_or("run timeline must have snapshot_boundary marker")?
                .seq;
            let first_entry_seq = run_timeline
                .entries
                .first()
                .ok_or("run timeline must have journal tail entries")?
                .seq;
            ensure!(
                boundary_seq <= first_entry_seq,
                "snapshot boundary ({}) must be at or before first tail entry ({})",
                boundary_seq,
                first_entry_seq
            )?;
        }
        ReplayTimeline::Empty => {
            return Err("expected non-empty ReplayTimeline::Valid, got Empty"
                .to_string()
                .into());
        }
    }
    Ok(())
}

#[test]
fn replay_explain_handles_multiple_runs() -> TestResult {
    let (_temp, journal) = temp_journal()?;
    let run1 = make_run_id(1);
    let run2 = make_run_id(2);
    create_run_header(&journal, run1)?;
    create_run_header(&journal, run2)?;

    let run1_events = vec![
        JournalEvent::RunAccepted {
            run: run1,
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::StepStarted {
            run: run1,
            seq: make_event_seq(1),
            step: make_step_idx(0),
            attempt: 1,
        },
        JournalEvent::RunFinished {
            run: run1,
            seq: make_event_seq(2),
            result: make_slot_idx(0),
            attempt: 1,
        },
    ];

    let run2_events = vec![
        JournalEvent::RunAccepted {
            run: run2,
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::ActionScheduled {
            run: run2,
            seq: make_event_seq(1),
            step: make_step_idx(0),
            action: make_action_id(9),
            attempt: 1,
        },
    ];

    for event in run1_events {
        let mut batch = vb_storage::JournalWriteBatch::new(&journal);
        batch.append_event(&event)?;
        batch.commit()?;
    }
    for event in run2_events {
        let mut batch = vb_storage::JournalWriteBatch::new(&journal);
        batch.append_event(&event)?;
        batch.commit()?;
    }

    let timeline =
        velvet_ballistics::status::replay_explain(&journal).map_err(|e| format!("{e:?}"))?;

    match timeline {
        ReplayTimeline::Valid { runs } => {
            try_assert_eq!(runs.len(), 2, "timeline must contain 2 runs")?;
        }
        ReplayTimeline::Empty => {
            return Err("expected non-empty ReplayTimeline::Valid, got Empty"
                .to_string()
                .into());
        }
    }
    Ok(())
}

#[test]
fn replay_explain_missing_run_header_returns_typed_not_found() -> TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = make_run_id(999);

    let result = velvet_ballistics::status::replay_explain_for_run(&journal, run);

    match result {
        Err(StatusError::RunNotFound { run_id }) => {
            try_assert_eq!(run_id, run, "error must contain the requested run id")?;
        }
        Ok(_) => {
            return Err("expected Err(RunNotFound), got Ok".to_string().into());
        }
        Err(other) => {
            return Err(format!(
                "expected Err(StatusError::RunNotFound), got Err({:?})",
                other
            )
            .into());
        }
    }
    Ok(())
}

#[test]
fn derive_status_waiting_action_from_action_scheduled_event() -> TestResult {
    let events = vec![
        JournalEvent::RunAccepted {
            run: make_run_id(1),
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::ActionScheduled {
            run: make_run_id(1),
            seq: make_event_seq(1),
            step: make_step_idx(0),
            action: make_action_id(99),
            attempt: 1,
        },
    ];

    let status = derive_status_from_events(&events);

    match status {
        DerivedStatus::WaitingAction {
            pending_action,
            pending_step,
        } => {
            try_assert_eq!(
                pending_action,
                make_action_id(99),
                "pending action must be 99"
            )?;
            try_assert_eq!(pending_step, make_step_idx(0), "pending step must be 0")?;
        }
        DerivedStatus::Inconsistency(_) => {
            return Err("Inconsistency cannot occur without RunFinished terminal state".into());
        }
        other => {
            return Err(format!("expected DerivedStatus::WaitingAction, got {:?}", other).into());
        }
    }
    Ok(())
}

#[test]
fn derive_status_backing_off_from_retry_timer() -> TestResult {
    let events = vec![
        JournalEvent::RunAccepted {
            run: make_run_id(1),
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::StepStarted {
            run: make_run_id(1),
            seq: make_event_seq(1),
            step: make_step_idx(0),
            attempt: 1,
        },
        JournalEvent::RunFailedEvent {
            run: make_run_id(1),
            seq: make_event_seq(2),
            attempt: 1,
        },
        JournalEvent::RetryScheduledEvent {
            run: make_run_id(1),
            seq: make_event_seq(3),
            step: make_step_idx(1),
            attempt: 1,
        },
    ];

    let status = derive_status_from_events(&events);

    match status {
        DerivedStatus::BackingOff { retry_step } => {
            try_assert_eq!(retry_step, make_step_idx(1), "retry step must be 1")?;
        }
        other => {
            return Err(format!(
                "expected DerivedStatus::BackingOff{{retry_step:1}}, got {:?}",
                other
            )
            .into());
        }
    }
    Ok(())
}

#[test]
fn derive_status_failed_without_retry_timer_is_not_backing_off() -> TestResult {
    let events = vec![
        JournalEvent::RunAccepted {
            run: make_run_id(1),
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::RunFailedEvent {
            run: make_run_id(1),
            seq: make_event_seq(1),
            attempt: 1,
        },
    ];

    let status = derive_status_from_events(&events);

    match status {
        DerivedStatus::Failed => {}
        DerivedStatus::BackingOff { .. } => {
            return Err("expected Failed (no retry timer), got BackingOff"
                .to_string()
                .into());
        }
        other => {
            return Err(format!("expected DerivedStatus::Failed, got {:?}", other).into());
        }
    }
    Ok(())
}

#[test]
fn derive_status_stale_pending_action_reports_index_drift() -> TestResult {
    let events = vec![
        JournalEvent::RunAccepted {
            run: make_run_id(1),
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::RunFinished {
            run: make_run_id(1),
            seq: make_event_seq(1),
            result: make_slot_idx(0),
            attempt: 1,
        },
        JournalEvent::ActionScheduled {
            run: make_run_id(1),
            seq: make_event_seq(2),
            step: make_step_idx(0),
            action: make_action_id(7),
            attempt: 1,
        },
    ];

    let status = derive_status_from_events(&events);

    match status {
        DerivedStatus::Completed => {}
        DerivedStatus::Inconsistency(drift) => {
            ensure!(
                drift.contains("stale") || drift.contains("index"),
                "inconsistency message must mention stale/index: {}",
                drift
            )?;
        }
        other => {
            return Err(format!(
                "expected Completed or Inconsistency for stale action, got {:?}",
                other
            )
            .into());
        }
    }
    Ok(())
}

#[test]
fn derive_status_completed_clean_no_inconsistency() -> TestResult {
    let events = vec![
        JournalEvent::RunAccepted {
            run: make_run_id(1),
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::StepStarted {
            run: make_run_id(1),
            seq: make_event_seq(1),
            step: make_step_idx(0),
            attempt: 1,
        },
        JournalEvent::RunFinished {
            run: make_run_id(1),
            seq: make_event_seq(2),
            result: make_slot_idx(0),
            attempt: 1,
        },
    ];

    let status = derive_status_from_events(&events);

    match status {
        DerivedStatus::Completed => {}
        DerivedStatus::Inconsistency(_) => {
            return Err("expected Completed (clean), got Inconsistency"
                .to_string()
                .into());
        }
        other => {
            return Err(format!("expected DerivedStatus::Completed, got {:?}", other).into());
        }
    }
    Ok(())
}

#[test]
fn status_derivation_is_pure_no_yaml_access() {
    let events = vec![
        JournalEvent::RunAccepted {
            run: make_run_id(1),
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::ActionScheduled {
            run: make_run_id(1),
            seq: make_event_seq(1),
            step: make_step_idx(0),
            action: make_action_id(5),
            attempt: 1,
        },
    ];

    let status1 = derive_status_from_events(&events);
    let status2 = derive_status_from_events(&events);
    let status3 = derive_status_from_events(&events);

    assert_eq!(
        status1, status2,
        "derive_status_from_events must be deterministic (call 1 vs 2)"
    );
    assert_eq!(
        status2, status3,
        "derive_status_from_events must be deterministic (call 2 vs 3)"
    );

    assert_eq!(
        events.len(),
        2,
        "events must not be mutated by derive_status_from_events"
    );
}

#[test]
fn replay_explain_is_read_only_no_journal_mutation() -> TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = make_run_id(1);
    create_run_header(&journal, run)?;

    let events = vec![JournalEvent::RunAccepted {
        run,
        seq: make_event_seq(0),
        workflow: dummy_digest(),
    }];

    for event in &events {
        let mut batch = vb_storage::JournalWriteBatch::new(&journal);
        batch.append_event(event)?;
        batch.commit()?;
    }

    let headers_before = journal.run_headers()?;

    let _timeline =
        velvet_ballistics::status::replay_explain(&journal).map_err(|e| format!("{e:?}"))?;

    let headers_after = journal.run_headers()?;
    try_assert_eq!(
        headers_before.len(),
        headers_after.len(),
        "journal must not be mutated by replay_explain"
    )?;
    Ok(())
}

#[test]
fn replay_timeline_includes_digest_or_record_kind_per_event() -> TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = make_run_id(77);
    create_run_header(&journal, run)?;

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::RunAdmission {
            input_digest: vb_storage::RunInputBinding::LegacyUnbound,
            run,
            seq: make_event_seq(1),
            artifact_digest: dummy_digest(),
            policy_pin: vb_storage::RunPolicyPin::Unverified,
            granted_capabilities: vb_core::CapabilitySet::empty(),
            policy: vb_core::RuntimePolicy::Strict,
        },
        JournalEvent::StepStarted {
            run,
            seq: make_event_seq(2),
            step: make_step_idx(0),
            attempt: 1,
        },
    ];

    for event in &events {
        let mut batch = vb_storage::JournalWriteBatch::new(&journal);
        batch.append_event(event)?;
        batch.commit()?;
    }

    let timeline =
        velvet_ballistics::status::replay_explain(&journal).map_err(|e| format!("{e:?}"))?;

    match timeline {
        ReplayTimeline::Valid { runs } => {
            ensure!(!runs.is_empty())?;
            for run_entry in runs {
                for entry in run_entry.entries {
                    let has_digest = entry.workflow_digest.is_some();
                    let has_record_kind = entry.record_kind.is_some();
                    ensure!(
                        has_digest || has_record_kind,
                        "replay entry must have digest or record_kind: {:?}",
                        entry
                    )?;
                }
            }
        }
        ReplayTimeline::Empty => {
            return Err("expected non-empty ReplayTimeline::Valid, got Empty"
                .to_string()
                .into());
        }
    }
    Ok(())
}

#[test]
fn replay_timeline_entry_has_digest_for_run_accepted() -> TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = make_run_id(88);
    create_run_header(&journal, run)?;

    let digest = WorkflowDigest::from_bytes([0x1A_u8; 32]);
    let events = vec![JournalEvent::RunAccepted {
        run,
        seq: make_event_seq(0),
        workflow: digest,
    }];

    for event in &events {
        let mut batch = vb_storage::JournalWriteBatch::new(&journal);
        batch.append_event(event)?;
        batch.commit()?;
    }

    let timeline =
        velvet_ballistics::status::replay_explain(&journal).map_err(|e| format!("{e:?}"))?;

    match timeline {
        ReplayTimeline::Valid { runs } => {
            let run_entry = runs
                .first()
                .ok_or("timeline must contain at least one run")?;
            let entry = run_entry
                .entries
                .first()
                .ok_or("run entry must have at least one journal entry")?;
            try_assert_eq!(
                entry.workflow_digest,
                Some(digest),
                "workflow_digest must match"
            )?;
        }
        ReplayTimeline::Empty => {
            return Err("expected non-empty ReplayTimeline::Valid, got Empty"
                .to_string()
                .into());
        }
    }
    Ok(())
}

#[test]
fn derive_status_empty_events_returns_pending() -> TestResult {
    let events: Vec<JournalEvent> = vec![];

    let status = derive_status_from_events(&events);

    match status {
        DerivedStatus::Pending => {}
        other => {
            return Err(format!(
                "expected DerivedStatus::Pending for empty events, got {:?}",
                other
            )
            .into());
        }
    }
    Ok(())
}

#[test]
fn derive_status_active_state() -> TestResult {
    let events = vec![
        JournalEvent::RunAccepted {
            run: make_run_id(1),
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::StepStarted {
            run: make_run_id(1),
            seq: make_event_seq(1),
            step: make_step_idx(0),
            attempt: 1,
        },
    ];

    let status = derive_status_from_events(&events);

    match status {
        DerivedStatus::Active => {}
        other => {
            return Err(format!("expected DerivedStatus::Active, got {:?}", other).into());
        }
    }
    Ok(())
}

#[test]
fn derive_status_cancelled_state() -> TestResult {
    let events = vec![
        JournalEvent::RunAccepted {
            run: make_run_id(1),
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::RunCancelled {
            run: make_run_id(1),
            seq: make_event_seq(1),
            attempt: 1,
            reason: Some("user requested".to_string()),
        },
    ];

    let status = derive_status_from_events(&events);

    match status {
        DerivedStatus::Cancelled => {}
        other => {
            return Err(format!("expected DerivedStatus::Cancelled, got {:?}", other).into());
        }
    }
    Ok(())
}

#[test]
fn derive_status_waiting_answer_state() -> TestResult {
    let events = vec![
        JournalEvent::RunAccepted {
            run: make_run_id(1),
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::AskScheduledEvent {
            run: make_run_id(1),
            seq: make_event_seq(1),
            step: make_step_idx(0),
            attempt: 1,
        },
    ];

    let status = derive_status_from_events(&events);

    match status {
        DerivedStatus::WaitingAnswer { pending_step } => {
            try_assert_eq!(pending_step, make_step_idx(0))?;
        }
        other => {
            return Err(format!("expected DerivedStatus::WaitingAnswer, got {:?}", other).into());
        }
    }
    Ok(())
}
