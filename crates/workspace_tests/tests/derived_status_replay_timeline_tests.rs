#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use vb_core::ids::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_storage::{EventSeq, FjallJournal, JournalEvent};
use velvet_ballistics::lifecycle::test_helpers::create_run_header;
use velvet_ballistics::status::ReplayTimeline;
use velvet_ballistics::status::StatusError;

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

#[test]
fn replay_explain_returns_journal_entries_in_order() -> TestResult {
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
            let first_entry_seq = run_timeline
                .entries
                .first()
                .ok_or("run timeline must have journal tail entries")?
                .seq;
            try_assert_eq!(first_entry_seq, 0, "first journal entry must be preserved")?;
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
fn replay_status_wait_yields_to_finish_and_uses_durable_boundary() -> TestResult {
    use vb_core::workflow::LifecycleState;
    use velvet_ballistics::status::{replay_explain, replay_explain_for_run};

    let (_temp, journal) = temp_journal()?;
    let run = make_run_id(87);
    create_run_header(&journal, run)?;
    let append = |event: JournalEvent| -> TestResult {
        let mut batch = vb_storage::JournalWriteBatch::new(&journal);
        batch.append_event(&event)?;
        batch.commit()?;
        Ok(())
    };
    append(JournalEvent::RunAccepted {
        run,
        seq: make_event_seq(0),
        workflow: WorkflowDigest::from_bytes([0x42; 32]),
    })?;
    append(JournalEvent::WaitScheduledEvent {
        run,
        seq: make_event_seq(1),
        step: make_step_idx(4),
        attempt: 1,
    })?;
    let read = || replay_explain_for_run(&journal, run).map_err(|e| format!("{e:?}"));
    let waiting = read()?;
    try_assert_eq!(
        waiting.lifecycle,
        LifecycleState::WaitingAnswer,
        "open wait"
    )?;
    try_assert_eq!(waiting.snapshot_seq, None, "first row is not a snapshot")?;
    append(JournalEvent::WaitResolvedEvent {
        run,
        seq: make_event_seq(2),
        step: make_step_idx(4),
        attempt: 1,
    })?;
    let active = read()?;
    let resolved = active
        .entries
        .iter()
        .find(|e| e.seq == 2)
        .ok_or("missing resolution")?;
    try_assert_eq!(resolved.event_type, "WaitResolved", "event name")?;
    try_assert_eq!(resolved.step, Some(4), "resolved step")?;
    try_assert_eq!(
        resolved.record_kind,
        Some(vb_storage::RecordKind::WaitResolved),
        "record identity"
    )?;
    for seq in [2, 1] {
        journal.put_snapshot(&vb_storage::RunSnapshot {
            run,
            seq: make_event_seq(seq),
            workflow: WorkflowDigest::from_bytes([0x42; 32]),
            slots: vec![],
            taint: vec![],
        })?;
    }
    let at_boundary = read()?;
    try_assert_eq!(
        at_boundary.lifecycle,
        LifecycleState::Active,
        "empty replay tail still has state"
    )?;
    try_assert_eq!(at_boundary.entries.len(), 0, "exclude the snapshot row")?;
    append(JournalEvent::RunFinished {
        run,
        seq: make_event_seq(3),
        result: make_slot_idx(0),
        attempt: 1,
    })?;
    let finished = read()?;
    try_assert_eq!(
        finished.lifecycle,
        LifecycleState::Completed,
        "terminal wins"
    )?;
    try_assert_eq!(finished.snapshot_seq, Some(2), "highest durable sequence")?;
    try_assert_eq!(finished.entries.len(), 1, "only the replay tail")?;
    let all = replay_explain(&journal).map_err(|e| format!("{e:?}"))?;
    try_assert_eq!(
        all,
        ReplayTimeline::Valid {
            runs: vec![finished]
        },
        "same projection"
    )?;
    Ok(())
}
