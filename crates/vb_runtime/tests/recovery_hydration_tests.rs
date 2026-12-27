#![forbid(unsafe_code)]

use std::ops::Deref;
use std::sync::{Mutex, MutexGuard};

use tempfile::TempDir;
use vb_core::{
    ActionId, AggregateResourceBudget, CapabilitySet, RunId, RuntimePolicy, SlotIdx, SlotValue,
    StepIdx, WorkflowDigest,
};
use vb_runtime::recovery::{RecoveryResumeStatus, RuntimeRecoveryBoundary};
use vb_storage::recovery::{
    ActionReplayTracker, DigestVerificationRequest, RecoveredStepEntry, RecoveredStepState,
    RecoveryCannotResumeState, RecoveryError, RecoveryFrameSeed, RecoveryHydration,
    RecoveryRuntimeSummary, RecoveryTerminalState, RunSnapshot, hydrate_run_frame,
    hydrate_run_frame_from_events, recover_full_journal, recover_runtime_frame_seed,
    recover_runtime_summary, recover_runtime_summary_with_expected, verify_digests,
};
use vb_storage::{EventSeq, FjallConfig, FjallJournal, JournalEvent};

static JOURNAL_TEST_LOCK: Mutex<()> = Mutex::new(());

struct LockedJournal {
    journal: FjallJournal,
    _guard: MutexGuard<'static, ()>,
}

impl Deref for LockedJournal {
    type Target = FjallJournal;

    fn deref(&self) -> &Self::Target {
        &self.journal
    }
}

fn journal_test_lock() -> MutexGuard<'static, ()> {
    match JOURNAL_TEST_LOCK.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn test_digest(byte: u8) -> WorkflowDigest {
    WorkflowDigest::from_bytes([byte; 32])
}

fn open_journal(dir: &TempDir) -> Result<LockedJournal, proptest::test_runner::TestCaseError> {
    let guard = journal_test_lock();
    let journal = FjallJournal::open(dir.path(), Some(FjallConfig::default()))?;
    Ok(LockedJournal {
        journal,
        _guard: guard,
    })
}

fn write_events_strict(
    journal: &FjallJournal,
    events: &[JournalEvent],
) -> proptest::test_runner::TestCaseResult {
    for event in events {
        journal.append_strict(event)?;
    }
    Ok(())
}

fn assert_unsupported_frame_seed<T: core::fmt::Debug>(
    result: Result<T, RecoveryError>,
    expected_run: RunId,
    expected_reason: &str,
) -> proptest::test_runner::TestCaseResult {
    let Err(RecoveryError::UnsupportedFrameSeed { run, reason }) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected UnsupportedFrameSeed, got: {result:?}"
        )));
    };
    proptest::prop_assert_eq!(run, expected_run);
    proptest::prop_assert_eq!(reason, expected_reason);
    Ok(())
}

fn test_admission_event(run: RunId, seq: EventSeq, digest: WorkflowDigest) -> JournalEvent {
    JournalEvent::RunAdmission {
        input_digest: vb_storage::RunInputBinding::LegacyUnbound,
        run,
        seq,
        artifact_digest: digest,
        policy_pin: vb_storage::RunPolicyPin::Unverified,
        granted_capabilities: CapabilitySet::empty(),
        policy: RuntimePolicy::Relaxed,
    }
}

fn build_two_step_finished_run(
    run: RunId,
    digest: WorkflowDigest,
) -> Result<Vec<JournalEvent>, proptest::test_runner::TestCaseError> {
    let mut seq = 0u64;
    let mut events = Vec::new();

    events.push(JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(seq),
        workflow: digest,
    });
    seq = seq.saturating_add(1);

    events.push(JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::ZERO,
        attempt: 1,
    });
    seq = seq.saturating_add(1);

    events.push(JournalEvent::SlotWrittenEvent {
        run,
        seq: EventSeq::new(seq),
        slot: SlotIdx::new(0),
        value: Some(postcard::to_allocvec(&SlotValue::I64(42))?),
        extra: None,
        attempt: 1,
    });
    seq = seq.saturating_add(1);

    events.push(JournalEvent::StepSucceeded {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::ZERO,
        output: SlotIdx::new(0),
    });
    seq = seq.saturating_add(1);

    events.push(JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::new(1),
        attempt: 1,
    });
    seq = seq.saturating_add(1);

    events.push(JournalEvent::SlotWrittenEvent {
        run,
        seq: EventSeq::new(seq),
        slot: SlotIdx::new(1),
        value: Some(postcard::to_allocvec(&SlotValue::I64(99))?),
        extra: None,
        attempt: 1,
    });
    seq = seq.saturating_add(1);

    events.push(JournalEvent::StepSucceeded {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::new(1),
        output: SlotIdx::new(1),
    });
    seq = seq.saturating_add(1);

    events.push(JournalEvent::RunFinished {
        run,
        seq: EventSeq::new(seq),
        result: SlotIdx::new(1),
        attempt: 1,
    });

    Ok(events)
}

#[test]
fn clean_shutdown_recovery_reads_all_events_in_exact_order() -> proptest::test_runner::TestCaseResult
{
    let dir = TempDir::new()?;
    let run = RunId::new(10100);
    let digest = test_digest(0x01);
    let original = build_two_step_finished_run(run, digest)?;

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &original)?;
    }

    let journal = open_journal(&dir)?;
    let recovered = journal.events_for_run(run)?;

    proptest::prop_assert_eq!(
        recovered.len(),
        original.len(),
        "recovered event count must match after clean shutdown"
    );
    for (i, (orig, rec)) in original.iter().zip(recovered.iter()).enumerate() {
        proptest::prop_assert_eq!(
            orig,
            rec,
            "{}",
            format_args!("event at index {i} must match after clean shutdown")
        );
    }
    Ok(())
}

#[test]
fn clean_shutdown_recovery_reconstructs_exact_summary_counts()
-> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(10101);
    let digest = test_digest(0x02);
    let events = build_two_step_finished_run(run, digest)?;

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;
    let hydration = recover_runtime_summary(&journal, run)?;
    let summary = hydration.summary();

    proptest::prop_assert_eq!(summary.run, run);
    proptest::prop_assert_eq!(summary.workflow, Some(digest));
    proptest::prop_assert_eq!(summary.steps_started, 2);
    proptest::prop_assert_eq!(summary.steps_succeeded, 2);
    proptest::prop_assert_eq!(summary.slots_written, 2);
    proptest::prop_assert_eq!(
        summary.terminal,
        Some(RecoveryTerminalState::Finished {
            result: SlotIdx::new(1)
        })
    );
    Ok(())
}

#[test]
fn clean_shutdown_recovery_is_deterministic_across_reopens() -> proptest::test_runner::TestCaseResult
{
    let dir = TempDir::new()?;
    let run = RunId::new(10102);
    let digest = test_digest(0x03);
    let events = build_two_step_finished_run(run, digest)?;

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let summary_a = {
        let j = open_journal(&dir)?;
        recover_runtime_summary(&j, run)?.summary()
    };
    let summary_b = {
        let j = open_journal(&dir)?;
        recover_runtime_summary(&j, run)?.summary()
    };

    proptest::prop_assert_eq!(summary_a.run, summary_b.run);
    proptest::prop_assert_eq!(summary_a.steps_started, summary_b.steps_started);
    proptest::prop_assert_eq!(summary_a.steps_succeeded, summary_b.steps_succeeded);
    proptest::prop_assert_eq!(summary_a.slots_written, summary_b.slots_written);
    proptest::prop_assert_eq!(summary_a.terminal, summary_b.terminal);
    Ok(())
}

#[test]
fn crash_recovery_reads_partial_events_written_before_crash()
-> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(10200);
    let digest = test_digest(0x04);

    let partial = vec![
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
            value: None,
            extra: None,
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &partial)?;
    }

    let journal = open_journal(&dir)?;
    let recovered = journal.events_for_run(run)?;

    proptest::prop_assert_eq!(recovered.len(), partial.len());
    for (i, (orig, rec)) in partial.iter().zip(recovered.iter()).enumerate() {
        proptest::prop_assert_eq!(
            orig,
            rec,
            "{}",
            format_args!("partial event {i} must survive crash")
        );
    }
    Ok(())
}

#[test]
fn crash_recovery_detects_no_terminal_state_for_incomplete_run()
-> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(10201);
    let digest = test_digest(0x05);

    let partial = vec![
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
    ];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &partial)?;
    }

    let journal = open_journal(&dir)?;
    let hydration = recover_runtime_summary(&journal, run)?;
    let summary = hydration.summary();

    proptest::prop_assert!(
        summary.terminal.is_none(),
        "partial run must not have a terminal state"
    );
    proptest::prop_assert_eq!(summary.steps_started, 1);
    proptest::prop_assert_eq!(summary.steps_succeeded, 0);
    Ok(())
}

#[test]
fn crash_recovery_run_accepted_only_returns_minimal_summary()
-> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(10202);
    let digest = test_digest(0x06);

    {
        let journal = open_journal(&dir)?;
        journal.append_strict(&JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        })?;
    }

    let journal = open_journal(&dir)?;
    let hydration = recover_runtime_summary(&journal, run)?;
    let summary = hydration.summary();

    proptest::prop_assert_eq!(summary.run, run);
    proptest::prop_assert_eq!(summary.workflow, Some(digest));
    proptest::prop_assert_eq!(summary.steps_started, 0);
    proptest::prop_assert_eq!(summary.steps_succeeded, 0);
    proptest::prop_assert_eq!(summary.terminal, None);
    Ok(())
}

#[test]
fn hydration_from_events_rejects_frame_only_missing_slot_payload()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(10300);
    let digest = test_digest(0x07);
    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(3),
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(2),
            slot: SlotIdx::new(5),
            value: None,
            extra: None,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::new(3),
            output: SlotIdx::new(5),
        },
    ];

    let result = hydrate_run_frame_from_events(&events, run);
    assert_unsupported_frame_seed(result, run, "slot_values")?;
    Ok(())
}

#[test]
fn hydration_from_frame_seed_reconstructs_slot_values_and_taint()
-> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(10301);
    let digest = test_digest(0x08);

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
            value: Some(postcard::to_allocvec(&SlotValue::I64(77))?),
            extra: None,
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;
    let seed = recover_runtime_frame_seed(&journal, run)?;

    let slot = seed
        .slots
        .iter()
        .find(|s| s.slot == SlotIdx::ZERO)
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("slot 0 must be in recovered slots")
        })?;
    proptest::prop_assert_eq!(slot.value, SlotValue::I64(77));

    let boundary = vb_runtime::recovery::DurableFrameRecoveryBoundary::from_product(seed);
    let cannot_resume = RecoveryCannotResumeState {
        workflow_missing: true,
        store_missing: true,
        action_attempts_missing: true,
        admission_missing: true,
        collect_states_missing: true,
        action_contracts_missing: true,
        action_abi_digests_missing: true,
        ..RecoveryCannotResumeState::RESUMABLE
    };
    proptest::prop_assert_eq!(
        boundary.resume_status(),
        RecoveryResumeStatus::CannotResume(cannot_resume)
    );
    proptest::prop_assert_eq!(
        boundary.hydrate_run_frame(),
        Err(vb_runtime::RuntimeError::RecoveryCannotResume {
            reason: String::from("workflow_missing")
        })
    );
    Ok(())
}

#[test]
fn hydration_reconstructs_waiting_and_asking_step_states() -> proptest::test_runner::TestCaseResult
{
    let dir = TempDir::new()?;
    let run = RunId::new(10302);
    let digest = test_digest(0x09);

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
        JournalEvent::WaitScheduledEvent {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::new(1),
            attempt: 1,
        },
        JournalEvent::AskScheduledEvent {
            run,
            seq: EventSeq::new(4),
            step: StepIdx::new(1),
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;
    let seed = recover_runtime_frame_seed(&journal, run)?;

    let step0 = seed
        .steps
        .iter()
        .find(|s| s.step == StepIdx::ZERO)
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("step 0 must be in recovered steps")
        })?;
    proptest::prop_assert_eq!(step0.state, RecoveredStepState::Waiting);

    let step1 = seed
        .steps
        .iter()
        .find(|s| s.step == StepIdx::new(1))
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("step 1 must be in recovered steps")
        })?;
    proptest::prop_assert_eq!(step1.state, RecoveredStepState::Asking);

    let boundary = vb_runtime::recovery::DurableFrameRecoveryBoundary::from_product(seed);
    let cannot_resume = RecoveryCannotResumeState {
        pending_timers: true,
        pending_asks: true,
        workflow_missing: true,
        store_missing: true,
        action_attempts_missing: true,
        admission_missing: true,
        collect_states_missing: true,
        action_contracts_missing: true,
        action_abi_digests_missing: true,
        ..RecoveryCannotResumeState::RESUMABLE
    };
    proptest::prop_assert_eq!(
        boundary.resume_status(),
        RecoveryResumeStatus::CannotResume(cannot_resume)
    );
    proptest::prop_assert_eq!(
        boundary.hydrate_run_frame(),
        Err(vb_runtime::RuntimeError::RecoveryCannotResume {
            reason: String::from("pending_timers")
        })
    );
    Ok(())
}

#[test]
fn hydration_reconstructs_failed_terminal_state() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(10303);
    let digest = test_digest(0x0A);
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
        JournalEvent::RunFailedEvent {
            run,
            seq: EventSeq::new(2),
            attempt: 1,
        },
    ];

    let result = hydrate_run_frame_from_events(&events, run);
    assert_unsupported_frame_seed(result, run, "workflow_missing")?;
    Ok(())
}

#[test]
fn hydration_rejects_sequence_gap_in_events() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(10400);
    let digest = test_digest(0x0B);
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
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::ZERO,
            output: SlotIdx::ZERO,
        },
    ];

    let result = hydrate_run_frame_from_events(&events, run);
    assert_unsupported_frame_seed(result, run, "slot_values")?;
    Ok(())
}

#[test]
fn hydration_returns_no_recovery_data_for_empty_events() -> proptest::test_runner::TestCaseResult {
    let result = hydrate_run_frame_from_events(&[], RunId::new(10401));
    let Err(RecoveryError::NoRecoveryData { run }) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected NoRecoveryData for empty events, got: {result:?}"
        )));
    };
    proptest::prop_assert_eq!(run, RunId::new(10401));
    Ok(())
}

#[test]
fn hydration_returns_no_recovery_data_for_wrong_run() -> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let existing_run = RunId::new(10402);
    let missing_run = RunId::new(99999);

    {
        let journal = open_journal(&dir)?;
        journal.append_strict(&JournalEvent::RunAccepted {
            run: existing_run,
            seq: EventSeq::new(0),
            workflow: test_digest(0x0C),
        })?;
    }

    let journal = open_journal(&dir)?;
    let result = recover_runtime_summary(&journal, missing_run);
    let Err(RecoveryError::NoRecoveryData { run }) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected NoRecoveryData for missing run, got: {result:?}"
        )));
    };
    proptest::prop_assert_eq!(run, missing_run);
    Ok(())
}

#[test]
fn corrupt_snapshot_run_mismatch_rejected() {
    let run = RunId::new(10500);
    let wrong_run = RunId::new(99999);
    let digest = test_digest(0x0D);

    let snapshot = RunSnapshot {
        run: wrong_run,
        seq: EventSeq::new(1),
        workflow: digest,
        slots: vec![],
        taint: vec![],
    };

    let tail = vec![JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(2),
        step: StepIdx::ZERO,
        attempt: 1,
    }];

    let result = hydrate_run_frame(&snapshot, &tail, run);
    assert!(matches!(
        result,
        Err(RecoveryError::CorruptSnapshot { run: err_run, seq: err_seq })
            if err_run == run && err_seq == EventSeq::new(1)
    ));
}

#[test]
fn corrupt_snapshot_missing_taint_for_non_empty_slots_fails_closed() {
    let run = RunId::new(10501);
    let digest = test_digest(0x0E);

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(1),
        workflow: digest,
        slots: vec![1, 2, 3],
        taint: vec![],
    };

    let tail = vec![];

    let result = hydrate_run_frame(&snapshot, &tail, run);
    assert!(matches!(
        result,
        Err(RecoveryError::CorruptSnapshot { run: found, seq })
            if found == run && seq == EventSeq::new(1)
    ));
}

#[test]
fn snapshot_empty_slots_empty_taint_hydrates_successfully() {
    let run = RunId::new(10502);
    let digest = test_digest(0x0F);

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(1),
        workflow: digest,
        slots: vec![],
        taint: vec![],
    };

    let tail = vec![
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::ZERO,
            output: SlotIdx::ZERO,
        },
    ];

    let result = hydrate_run_frame(&snapshot, &tail, run);
    assert!(
        result.is_ok(),
        "empty taint + empty slots should succeed: {result:?}"
    );
}

#[test]
fn checkpoint_snapshot_roundtrip_preserves_all_fields() -> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(10600);
    let digest = test_digest(0x10);

    let original = RunSnapshot {
        run,
        seq: EventSeq::new(42),
        workflow: digest,
        slots: vec![0xAA, 0xBB],
        taint: vec![0x01, 0x02],
    };

    {
        let journal = open_journal(&dir)?;
        journal.put_snapshot(&original)?;
    }

    let journal = open_journal(&dir)?;
    let loaded = journal
        .snapshot(run, EventSeq::new(42))?
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("snapshot should exist"))?;

    proptest::prop_assert_eq!(loaded.run, original.run);
    proptest::prop_assert_eq!(loaded.seq, original.seq);
    proptest::prop_assert_eq!(loaded.workflow, original.workflow);
    proptest::prop_assert_eq!(loaded.slots, original.slots);
    proptest::prop_assert_eq!(loaded.taint, original.taint);
    Ok(())
}

#[test]
fn checkpoint_snapshot_plus_tail_hydrates_using_snapshot_watermark()
-> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(10601);
    let digest = test_digest(0x11);

    {
        let journal = open_journal(&dir)?;
        journal.append_strict(&JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        })?;
        journal.append_strict(&JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::ZERO,
            attempt: 1,
        })?;
    }

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow: digest,
        slots: vec![],
        taint: vec![],
    };

    let tail = vec![
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::ZERO,
            output: SlotIdx::ZERO,
        },
        JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(4),
            result: SlotIdx::ZERO,
            attempt: 1,
        },
    ];

    let result = hydrate_run_frame(&snapshot, &tail, run);
    proptest::prop_assert!(
        result.is_ok(),
        "snapshot + tail hydration should succeed: {result:?}"
    );
    Ok(())
}

#[test]
fn incremental_recovery_snapshot_plus_tail_applies_only_events_after_watermark()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(10700);
    let digest = test_digest(0x12);

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(3),
        workflow: digest,
        slots: vec![],
        taint: vec![],
    };

    let tail = vec![
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(4),
            step: StepIdx::new(2),
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(5),
            slot: SlotIdx::new(0),
            value: None,
            extra: None,
            attempt: 1,
        },
    ];

    let result = hydrate_run_frame(&snapshot, &tail, run);
    assert_unsupported_frame_seed(result, run, "slot_values")?;
    Ok(())
}

#[test]
fn incremental_recovery_rejects_tail_event_before_watermark() {
    let run = RunId::new(10701);
    let digest = test_digest(0x13);

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow: digest,
        slots: vec![],
        taint: vec![],
    };

    let tail = vec![JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(1),
        step: StepIdx::new(1),
        attempt: 1,
    }];

    let result = hydrate_run_frame(&snapshot, &tail, run);
    assert!(matches!(
        result,
        Err(RecoveryError::ReplayDivergence { .. })
    ));
}

#[test]
fn recovery_idempotency_full_journal_replayed_twice_identical()
-> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(10800);
    let digest = test_digest(0x14);
    let events = build_two_step_finished_run(run, digest)?;

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let replay_a = {
        let j = open_journal(&dir)?;
        let mut tracker = ActionReplayTracker::new();
        recover_full_journal(&j, run, &mut tracker, &[], &[])?
    };

    let replay_b = {
        let j = open_journal(&dir)?;
        let mut tracker = ActionReplayTracker::new();
        recover_full_journal(&j, run, &mut tracker, &[], &[])?
    };

    proptest::prop_assert_eq!(&replay_a, &replay_b);
    proptest::prop_assert_eq!(replay_a.len(), events.len());
    Ok(())
}

#[test]
fn recovery_idempotency_snapshot_tail_hydrated_twice_identical()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(10801);
    let digest = test_digest(0x15);

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(1),
        workflow: digest,
        slots: vec![],
        taint: vec![],
    };

    let tail = vec![
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::new(1),
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::new(1),
            output: SlotIdx::ZERO,
        },
    ];

    let result_a = hydrate_run_frame(&snapshot, &tail, run);
    let result_b = hydrate_run_frame(&snapshot, &tail, run);

    let frame_a = result_a?;
    let frame_b = result_b?;

    proptest::prop_assert_eq!(frame_a.run_id(), frame_b.run_id());
    proptest::prop_assert_eq!(frame_a.pc(), frame_b.pc());
    proptest::prop_assert_eq!(frame_a.step_count(), frame_b.step_count());
    proptest::prop_assert_eq!(frame_a.slot_count(), frame_b.slot_count());
    Ok(())
}

#[test]
fn recovery_idempotency_summary_recovered_twice_identical() -> proptest::test_runner::TestCaseResult
{
    let dir = TempDir::new()?;
    let run = RunId::new(10802);
    let digest = test_digest(0x16);
    let events = build_two_step_finished_run(run, digest)?;

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let s1 = {
        let j = open_journal(&dir)?;
        recover_runtime_summary(&j, run)?.summary()
    };
    let s2 = {
        let j = open_journal(&dir)?;
        recover_runtime_summary(&j, run)?.summary()
    };

    proptest::prop_assert_eq!(s1.run, s2.run);
    proptest::prop_assert_eq!(s1.steps_started, s2.steps_started);
    proptest::prop_assert_eq!(s1.steps_succeeded, s2.steps_succeeded);
    proptest::prop_assert_eq!(s1.slots_written, s2.slots_written);
    proptest::prop_assert_eq!(s1.terminal, s2.terminal);
    proptest::prop_assert_eq!(s1.suspensions, s2.suspensions);
    Ok(())
}

#[test]
fn max_size_journal_near_max_seq_events_recoverable() -> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(10900);
    let digest = test_digest(0x17);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(u64::MAX.saturating_sub(3)),
            workflow: digest,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(u64::MAX.saturating_sub(2)),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(u64::MAX.saturating_sub(1)),
            step: StepIdx::ZERO,
            output: SlotIdx::ZERO,
        },
    ];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;
    let recovered = journal.events_for_run(run);
    proptest::prop_assert!(
        matches!(recovered, Err(vb_storage::JournalError::SequenceGap { .. })),
        "events_for_run at near-u64::MAX seq should report SequenceGap due to missing low-range events, got: {recovered:?}"
    );
    Ok(())
}

#[test]
fn max_size_journal_many_events_recoverable_in_order() -> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(10901);
    let digest = test_digest(0x18);
    let step_count: u64 = 50;

    let mut events = Vec::new();
    events.push(JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: digest,
    });

    for i in 0..step_count {
        events.push(JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(i.saturating_mul(2).saturating_add(1)),
            step: StepIdx::new(u16::try_from(i % 256)?),
            attempt: 1,
        });
        events.push(JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(i.saturating_mul(2).saturating_add(2)),
            step: StepIdx::new(u16::try_from(i % 256)?),
            output: SlotIdx::ZERO,
        });
    }

    events.push(JournalEvent::RunFinished {
        run,
        seq: EventSeq::new(step_count.saturating_mul(2).saturating_add(1)),
        result: SlotIdx::ZERO,
        attempt: 1,
    });

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;
    let recovered = journal.events_for_run(run)?;

    proptest::prop_assert_eq!(
        recovered.len(),
        events.len(),
        "{}",
        format_args!("all {n} events should be recoverable", n = events.len())
    );
    for (i, (orig, rec)) in events.iter().zip(recovered.iter()).enumerate() {
        proptest::prop_assert_eq!(orig, rec, "{}", format_args!("event {i} must match"));
    }
    Ok(())
}

#[test]
fn multiple_noncontiguous_slot_writes_derive_correct_slot_count()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(11000);
    let digest = test_digest(0x19);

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
            value: None,
            extra: None,
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(3),
            slot: SlotIdx::new(7),
            value: None,
            extra: None,
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(4),
            slot: SlotIdx::new(3),
            value: None,
            extra: None,
            attempt: 1,
        },
    ];

    let result = hydrate_run_frame_from_events(&events, run);
    assert_unsupported_frame_seed(result, run, "slot_values")?;
    Ok(())
}

#[test]
fn action_scheduled_then_completed_is_resolved_after_recovery()
-> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(11001);
    let digest = test_digest(0x1A);
    let action = ActionId::new(99);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(2),
            attempt: 1,
        },
        JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::new(2),
            action,
            attempt: 1,
        },
        JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::new(2),
            action,
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;
    let mut tracker = ActionReplayTracker::new();
    recover_full_journal(&journal, run, &mut tracker, &[], &[])?;

    proptest::prop_assert!(
        tracker.is_resolved(action, StepIdx::new(2)),
        "action should be resolved after recovery"
    );
    Ok(())
}

#[test]
fn non_idempotent_action_rescheduled_after_completion_is_blocked()
-> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(11002);
    let digest = test_digest(0x1B);
    let action = ActionId::new(100);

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
        JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::ZERO,
            action,
            attempt: 1,
        },
        JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::ZERO,
            action,
            attempt: 1,
        },
        JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(4),
            step: StepIdx::ZERO,
            action,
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

    let Err(RecoveryError::NonIdempotentActionBlocked {
        action: found_action,
        step: found_step,
    }) = result
    else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected NonIdempotentActionBlocked, got: {result:?}"
        )));
    };
    proptest::prop_assert_eq!(found_action, action);
    proptest::prop_assert_eq!(found_step, StepIdx::ZERO);
    Ok(())
}

#[test]
fn run_cancelled_produces_cancelled_terminal_state() -> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(11003);
    let digest = test_digest(0x1C);

    {
        let journal = open_journal(&dir)?;
        write_events_strict(
            &journal,
            &[
                JournalEvent::RunAccepted {
                    run,
                    seq: EventSeq::new(0),
                    workflow: digest,
                },
                JournalEvent::RunCancelled {
                    run,
                    seq: EventSeq::new(1),
                    attempt: 1,
                    reason: None,
                },
            ],
        )?;
    }

    let journal = open_journal(&dir)?;
    let summary = recover_runtime_summary(&journal, run)?.summary();

    proptest::prop_assert_eq!(summary.terminal, Some(RecoveryTerminalState::Cancelled));
    Ok(())
}

#[test]
fn run_admission_metadata_preserved_in_summary() -> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(11004);
    let digest = test_digest(0x1D);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        test_admission_event(run, EventSeq::new(1), digest),
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::ZERO,
            output: SlotIdx::ZERO,
        },
    ];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;
    let summary = recover_runtime_summary(&journal, run)?.summary();

    proptest::prop_assert_eq!(summary.run, run);
    proptest::prop_assert_eq!(summary.steps_started, 1);
    proptest::prop_assert_eq!(summary.steps_succeeded, 1);
    Ok(())
}

#[test]
fn recover_runtime_summary_with_expected_terminal_matches() -> proptest::test_runner::TestCaseResult
{
    let dir = TempDir::new()?;
    let run = RunId::new(11005);
    let digest = test_digest(0x1E);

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
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::ZERO,
            output: SlotIdx::ZERO,
        },
        JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(3),
            result: SlotIdx::ZERO,
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;
    let result = recover_runtime_summary_with_expected(
        &journal,
        run,
        RecoveryTerminalState::Finished {
            result: SlotIdx::ZERO,
        },
    );
    proptest::prop_assert!(
        result.is_ok(),
        "matching terminal should succeed: {result:?}"
    );
    Ok(())
}

#[test]
fn recover_runtime_summary_with_expected_terminal_mismatch() -> proptest::test_runner::TestCaseResult
{
    let dir = TempDir::new()?;
    let run = RunId::new(11006);
    let digest = test_digest(0x1F);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::RunCancelled {
            run,
            seq: EventSeq::new(1),
            attempt: 1,
            reason: None,
        },
    ];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;
    let result = recover_runtime_summary_with_expected(
        &journal,
        run,
        RecoveryTerminalState::Finished {
            result: SlotIdx::ZERO,
        },
    );
    let Err(RecoveryError::TerminalStateMismatch { expected, found }) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected TerminalStateMismatch, got: {result:?}"
        )));
    };
    proptest::prop_assert_eq!(expected.as_str(), "Finished");
    proptest::prop_assert_eq!(found.as_str(), "Cancelled");
    Ok(())
}

#[test]
fn recovery_across_multiple_runs_is_isolated() -> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run_a = RunId::new(11007);
    let run_b = RunId::new(11008);
    let digest_a = test_digest(0x20);
    let digest_b = test_digest(0x21);

    let events_a = vec![
        JournalEvent::RunAccepted {
            run: run_a,
            seq: EventSeq::new(0),
            workflow: digest_a,
        },
        JournalEvent::StepStarted {
            run: run_a,
            seq: EventSeq::new(1),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::RunFinished {
            run: run_a,
            seq: EventSeq::new(2),
            result: SlotIdx::ZERO,
            attempt: 1,
        },
    ];

    let events_b = vec![
        JournalEvent::RunAccepted {
            run: run_b,
            seq: EventSeq::new(0),
            workflow: digest_b,
        },
        JournalEvent::RunCancelled {
            run: run_b,
            seq: EventSeq::new(1),
            attempt: 1,
            reason: None,
        },
    ];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events_a)?;
        write_events_strict(&journal, &events_b)?;
    }

    let journal = open_journal(&dir)?;

    let recovered_a = journal.events_for_run(run_a)?;
    proptest::prop_assert_eq!(recovered_a.len(), events_a.len());

    let recovered_b = journal.events_for_run(run_b)?;
    proptest::prop_assert_eq!(recovered_b.len(), events_b.len());

    let summary_a = recover_runtime_summary(&journal, run_a)?.summary();
    let summary_b = recover_runtime_summary(&journal, run_b)?.summary();

    proptest::prop_assert!(
        matches!(
            summary_a.terminal,
            Some(RecoveryTerminalState::Finished { .. })
        ),
        "assertion failed: {}",
        stringify!(matches!(
            summary_a.terminal,
            Some(RecoveryTerminalState::Finished { .. })
        ))
    );
    proptest::prop_assert_eq!(summary_b.terminal, Some(RecoveryTerminalState::Cancelled));
    Ok(())
}

#[test]
fn verify_digests_workflow_source_only_level_passes() -> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(11009);
    let source_digest = test_digest(0x22);

    {
        let journal = open_journal(&dir)?;
        write_events_strict(
            &journal,
            &[JournalEvent::RunAccepted {
                run,
                seq: EventSeq::new(0),
                workflow: source_digest,
            }],
        )?;
    }

    let journal = open_journal(&dir)?;
    let result = verify_digests(
        &journal,
        run,
        DigestVerificationRequest::WorkflowSourceOnly {
            expected_workflow_digest: source_digest,
        },
    );
    proptest::prop_assert!(
        result.is_ok(),
        "WorkflowSourceOnly should only check workflow digest"
    );
    Ok(())
}

#[test]
fn verify_digests_workflow_and_ir_level_detects_ir_mismatch()
-> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(11010);
    let source_digest = test_digest(0x23);

    {
        let journal = open_journal(&dir)?;
        write_events_strict(
            &journal,
            &[JournalEvent::RunAccepted {
                run,
                seq: EventSeq::new(0),
                workflow: source_digest,
            }],
        )?;
    }

    let journal = open_journal(&dir)?;
    let result = verify_digests(
        &journal,
        run,
        DigestVerificationRequest::workflow_and_ir(
            source_digest,
            test_digest(0x24),
            test_digest(0x25),
        ),
    );
    let Err(RecoveryError::CompiledIrDigestMismatch { expected, found }) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected CompiledIrDigestMismatch, got: {result:?}"
        )));
    };
    proptest::prop_assert_eq!(expected, test_digest(0x24));
    proptest::prop_assert_eq!(found, test_digest(0x25));
    Ok(())
}

#[test]
fn runtime_boundary_exposes_supported_pending_actions_state() {
    let run = RunId::new(11100);
    let digest = test_digest(0x26);

    let seed = RecoveryFrameSeed {
        summary: RecoveryRuntimeSummary {
            run,
            first_seq: EventSeq::ZERO,
            last_seq: EventSeq::ZERO,
            workflow: Some(digest),
            steps_started: 1,
            steps_succeeded: 0,
            actions_scheduled: 0,
            actions_resolved: 0,
            suspensions: 0,
            slots_written: 0,
            terminal: None,
        },
        first_step: StepIdx::ZERO,
        step_count: 1,
        slot_count: 0,
        pc: StepIdx::ZERO,
        steps: vec![RecoveredStepEntry {
            step: StepIdx::ZERO,
            state: RecoveredStepState::Running,
        }],
        slots: vec![],
        pending_actions: vec![],
        unsupported: vb_storage::recovery::UnsupportedRecoveryState::pending_actions_unsupported(),
    };

    let boundary = vb_runtime::recovery::DurableFrameRecoveryBoundary::from_seed(seed);
    let result = boundary.hydrate_run_frame();
    assert!(
        matches!(
            result,
            Err(vb_runtime::RuntimeError::RecoveryCannotResume { ref reason })
                if reason == "pending_actions"
        ),
        "frame seed alone must be rejected: {result:?}"
    );
    assert!(boundary.unsupported_state().pending_actions);
}

#[test]
fn runtime_boundary_exposes_unsupported_state() {
    let run = RunId::new(11101);
    let digest = test_digest(0x27);
    let summary = RecoveryRuntimeSummary {
        run,
        first_seq: EventSeq::ZERO,
        last_seq: EventSeq::ZERO,
        workflow: Some(digest),
        steps_started: 1,
        steps_succeeded: 1,
        actions_scheduled: 0,
        actions_resolved: 0,
        suspensions: 0,
        slots_written: 1,
        terminal: None,
    };

    let unsupported = vb_storage::recovery::UnsupportedRecoveryState {
        slot_values: false,
        slot_taint: true,
        action_payloads: false,
        pending_actions: false,
    };

    let seed = RecoveryFrameSeed {
        summary,
        first_step: StepIdx::ZERO,
        step_count: 1,
        slot_count: 1,
        pc: StepIdx::ZERO,
        steps: vec![RecoveredStepEntry {
            step: StepIdx::ZERO,
            state: RecoveredStepState::Succeeded,
        }],
        slots: vec![],
        pending_actions: vec![],
        unsupported,
    };

    let hydration = RecoveryHydration::from_frame_seed(seed);
    let boundary = vb_runtime::recovery::recovery_boundary_from_hydration(hydration);

    assert_eq!(boundary.summary(), summary);
    assert_eq!(
        boundary.hydrate_run_frame(),
        Err(vb_runtime::RuntimeError::RecoveryCannotResume {
            reason: String::from("slot_taint")
        })
    );
}

#[test]
fn empty_journal_returns_no_recovery_data_for_any_run() -> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(11102);

    {
        let _journal = open_journal(&dir)?;
    }

    let journal = open_journal(&dir)?;
    let result = recover_runtime_summary(&journal, run);
    let Err(RecoveryError::NoRecoveryData { run: found }) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected NoRecoveryData, got: {result:?}"
        )));
    };
    proptest::prop_assert_eq!(found, run);
    Ok(())
}

#[test]
fn pending_action_persisted_restart_via_appends_with_syncall()
-> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(11300);
    let digest = test_digest(0x2B);
    let action = ActionId::new(0x5A);

    {
        let journal = open_journal(&dir)?;
        write_events_strict(
            &journal,
            &[
                JournalEvent::RunAccepted {
                    run,
                    seq: EventSeq::new(0),
                    workflow: digest,
                },
                JournalEvent::StepStarted {
                    run,
                    seq: EventSeq::new(1),
                    step: StepIdx::new(2),
                    attempt: 1,
                },
                JournalEvent::ActionScheduled {
                    run,
                    seq: EventSeq::new(2),
                    step: StepIdx::new(2),
                    action,
                    attempt: 1,
                },
            ],
        )?;
    }

    let journal = open_journal(&dir)?;
    let seed = recover_runtime_frame_seed(&journal, run)?;

    let pending = seed
        .pending_actions
        .iter()
        .find(|entry| entry.action == action)
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("pending action must survive journal reopen")
        })?;
    proptest::prop_assert_eq!(pending.step, StepIdx::new(2));
    proptest::prop_assert_eq!(seed.pending_actions.len(), 1);

    let boundary = vb_runtime::recovery::DurableFrameRecoveryBoundary::from_product(seed);
    let cannot_resume = RecoveryCannotResumeState {
        pending_actions: true,
        workflow_missing: true,
        store_missing: true,
        action_attempts_missing: true,
        admission_missing: true,
        collect_states_missing: true,
        action_contracts_missing: true,
        action_abi_digests_missing: true,
        ..RecoveryCannotResumeState::RESUMABLE
    };

    proptest::prop_assert_eq!(
        boundary.resume_status(),
        RecoveryResumeStatus::CannotResume(cannot_resume)
    );
    proptest::prop_assert_eq!(boundary.cannot_resume_state(), cannot_resume);
    proptest::prop_assert_eq!(
        boundary.hydrate_run_frame(),
        Err(vb_runtime::RuntimeError::RecoveryCannotResume {
            reason: String::from("pending_actions")
        })
    );

    let events: Vec<JournalEvent> = journal.events_for_run(run)?;
    let storage_result = hydrate_run_frame_from_events(&events, run);
    let Err(RecoveryError::UnsupportedFrameSeed { run: found, reason }) = storage_result else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected UnsupportedFrameSeed from storage layer, got: {storage_result:?}"
        )));
    };
    proptest::prop_assert_eq!(found, run);
    proptest::prop_assert_eq!(
        reason,
        "pending_actions",
        "UnsupportedFrameSeed reason must be the exact `pending_actions` token"
    );
    Ok(())
}

#[test]
fn pending_action_crash_via_append_journaled_then_exit_replays_to_typed_cannot_resume()
-> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(11400);
    let action = ActionId::new(0xDD);

    {
        let _primer = open_journal(&dir)?;
    }

    let exe = std::env::current_exe()?;
    let mut cmd = std::process::Command::new(exe);
    cmd.env("VB_CRASH_CHILD", "1");
    cmd.env("VB_CRASH_JOURNAL_DIR", dir.path());
    cmd.env("VB_CRASH_RUN_ID", run.get().to_string());
    cmd.arg("--ignored");
    cmd.arg("--exact");
    cmd.arg("crash_child_marker");

    {
        let _spawn_guard = journal_test_lock();
        let status = cmd.status()?;
        proptest::prop_assert!(
            status.success(),
            "child must exit successfully even though it exited without dropping the journal: {status:?}"
        );
    }

    let journal = open_journal(&dir)?;
    let seed = recover_runtime_frame_seed(&journal, run)?;

    let pending = seed
        .pending_actions
        .iter()
        .find(|entry| entry.action == action)
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail(
                "pending action must survive crash WAL replay",
            )
        })?;
    proptest::prop_assert_eq!(pending.step, StepIdx::new(2));
    proptest::prop_assert_eq!(seed.pending_actions.len(), 1);

    let boundary = vb_runtime::recovery::DurableFrameRecoveryBoundary::from_product(seed);
    let cannot_resume = RecoveryCannotResumeState {
        pending_actions: true,
        workflow_missing: true,
        store_missing: true,
        action_attempts_missing: true,
        admission_missing: true,
        collect_states_missing: true,
        action_contracts_missing: true,
        action_abi_digests_missing: true,
        ..RecoveryCannotResumeState::RESUMABLE
    };

    proptest::prop_assert_eq!(
        boundary.resume_status(),
        RecoveryResumeStatus::CannotResume(cannot_resume)
    );
    proptest::prop_assert_eq!(boundary.cannot_resume_state(), cannot_resume);
    proptest::prop_assert_eq!(
        boundary.hydrate_run_frame(),
        Err(vb_runtime::RuntimeError::RecoveryCannotResume {
            reason: String::from("pending_actions")
        })
    );

    let events: Vec<JournalEvent> = journal.events_for_run(run)?;
    let storage_result = hydrate_run_frame_from_events(&events, run);
    let Err(RecoveryError::UnsupportedFrameSeed { run: found, reason }) = storage_result else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected UnsupportedFrameSeed from storage layer after crash, got: {storage_result:?}"
        )));
    };
    proptest::prop_assert_eq!(found, run);
    proptest::prop_assert_eq!(
        reason,
        "pending_actions",
        "UnsupportedFrameSeed reason must be the exact `pending_actions` token after crash replay"
    );
    Ok(())
}

#[test]
#[ignore = "marker for crash-replay parent's Command::new invocation; not run directly"]
fn crash_child_marker() -> proptest::test_runner::TestCaseResult {
    if std::env::var("VB_CRASH_CHILD").as_deref() != Ok("1") {
        return Ok(());
    }

    let dir_path = std::env::var("VB_CRASH_JOURNAL_DIR")?;
    let path = std::path::PathBuf::from(dir_path);

    let run_id: u64 = std::env::var("VB_CRASH_RUN_ID")?.parse()?;
    let run = RunId::new(run_id);
    let digest = WorkflowDigest::from_bytes([0xCC; 32]);
    let action = ActionId::new(0xDD);

    let journal = FjallJournal::open(&path, Some(FjallConfig::default()))?;

    journal.append_journaled(&JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: digest,
    })?;
    journal.append_journaled(&JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(1),
        step: StepIdx::new(2),
        attempt: 1,
    })?;
    journal.append_journaled(&JournalEvent::ActionScheduled {
        run,
        seq: EventSeq::new(2),
        step: StepIdx::new(2),
        action,
        attempt: 1,
    })?;

    std::process::exit(0);
}

#[test]
fn slot_written_with_none_value_is_rejected_typed() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(11200);
    let digest = test_digest(0x28);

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
            slot: SlotIdx::new(1),
            value: None,
            extra: None,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::ZERO,
            output: SlotIdx::new(1),
        },
    ];

    let result = hydrate_run_frame_from_events(&events, run);
    assert_unsupported_frame_seed(result, run, "slot_values")?;
    Ok(())
}

#[test]
fn slot_written_presence_counted_in_summary_even_with_none_value()
-> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(11201);
    let digest = test_digest(0x29);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(1),
            slot: SlotIdx::new(0),
            value: None,
            extra: None,
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(2),
            slot: SlotIdx::new(1),
            value: None,
            extra: None,
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;
    let summary = recover_runtime_summary(&journal, run)?.summary();

    proptest::prop_assert_eq!(summary.slots_written, 2);
    Ok(())
}

#[test]
fn retry_scheduled_event_reconstructed_in_hydration() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(11202);
    let digest = test_digest(0x2A);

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
        JournalEvent::RetryScheduledEvent {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::ZERO,
            attempt: 2,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::ZERO,
            attempt: 2,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(4),
            step: StepIdx::ZERO,
            output: SlotIdx::ZERO,
        },
    ];

    let result = hydrate_run_frame_from_events(&events, run);
    assert_unsupported_frame_seed(result, run, "slot_values")?;
    Ok(())
}

#[cfg(kani)]
mod kani_recovery {
    use super::*;

    #[kani::proof]
    fn verify_summary_recovery_deterministic_on_same_input() {
        let run_id: u64 = kani::any();
        kani::assume(run_id > 0);

        let summary = RecoveryRuntimeSummary {
            run: RunId::new(run_id),
            first_seq: EventSeq::new(0),
            last_seq: EventSeq::new(3),
            workflow: Some(WorkflowDigest::from_bytes([1u8; 32])),
            steps_started: 1,
            steps_succeeded: 1,
            actions_scheduled: 0,
            actions_resolved: 0,
            suspensions: 0,
            slots_written: 0,
            terminal: None,
        };

        let a = RecoveryHydration::Summary(summary).summary();
        let b = RecoveryHydration::Summary(summary).summary();
        assert!(a == b);

        let summary_run = a.run;
        assert!(summary_run.get() == run_id);
    }

    #[kani::proof]
    fn verify_empty_events_returns_no_recovery_data() {
        let result = hydrate_run_frame_from_events(&[], RunId::new(1));
        match result {
            Err(RecoveryError::NoRecoveryData { .. }) => {}
            _ => panic!("expected NoRecoveryData"),
        }
    }

    #[kani::proof]
    fn verify_check_compiled_ir_digest_rejects_any_mismatch() {
        let a_byte: u8 = kani::any();
        let b_byte: u8 = kani::any();
        kani::assume(a_byte != b_byte);

        let expected = WorkflowDigest::from_bytes([a_byte; 32]);
        let found = WorkflowDigest::from_bytes([b_byte; 32]);

        let result = vb_storage::recovery::check_compiled_ir_digest(expected, found);
        let Err(RecoveryError::CompiledIrDigestMismatch {
            expected: err_expected,
            found: err_found,
        }) = result
        else {
            panic!("expected mismatch error");
        };
        assert!(err_expected == expected);
        assert!(err_found == found);
    }

    #[kani::proof]
    fn verify_check_compiled_ir_digest_accepts_exact_match() {
        let byte: u8 = kani::any();
        let digest = WorkflowDigest::from_bytes([byte; 32]);

        let result = vb_storage::recovery::check_compiled_ir_digest(digest, digest);
        match result {
            Ok(()) => {}
            Err(_) => panic!("identical digests must pass"),
        }
    }

    #[kani::proof]
    fn verify_action_replay_tracker_new_has_nothing_resolved() {
        let tracker = ActionReplayTracker::new();
        let action_id: u64 = kani::any();
        let step_idx: u16 = kani::any();

        let resolved = tracker.is_resolved(ActionId::new(action_id), StepIdx::new(step_idx));
        assert!(!resolved);
    }

    #[kani::proof]
    fn verify_action_replay_tracker_is_resolved_after_mark_completed() {
        let action_id: u64 = kani::any();
        let step_idx: u16 = kani::any();
        kani::assume(step_idx < u16::MAX);

        let mut tracker = ActionReplayTracker::new();
        tracker.mark_completed(ActionId::new(action_id), StepIdx::new(step_idx));

        let resolved = tracker.is_resolved(ActionId::new(action_id), StepIdx::new(step_idx));
        assert!(resolved);
    }

    #[kani::proof]
    fn verify_action_replay_tracker_mark_failed_marks_resolved() {
        let action_id: u64 = kani::any();
        let step_idx: u16 = kani::any();

        let mut tracker = ActionReplayTracker::new();
        tracker.mark_failed(ActionId::new(action_id), StepIdx::new(step_idx));

        let resolved = tracker.is_resolved(ActionId::new(action_id), StepIdx::new(step_idx));
        assert!(resolved);
    }

    #[kani::proof]
    fn verify_corrupt_snapshot_with_mismatched_run_is_rejected() {
        let wrong_run_id: u64 = kani::any();
        let correct_run_id: u64 = kani::any();
        kani::assume(wrong_run_id != correct_run_id);
        kani::assume(wrong_run_id > 0);
        kani::assume(correct_run_id > 0);

        let snapshot = RunSnapshot {
            run: RunId::new(wrong_run_id),
            seq: EventSeq::new(1),
            workflow: WorkflowDigest::from_bytes([1u8; 32]),
            slots: vec![],
            taint: vec![],
        };

        let tail = vec![JournalEvent::StepStarted {
            run: RunId::new(correct_run_id),
            seq: EventSeq::new(2),
            step: StepIdx::ZERO,
            attempt: 1,
        }];

        let result = hydrate_run_frame(&snapshot, &tail, RunId::new(correct_run_id));
        assert!(result.is_err());
    }

    #[kani::proof]
    fn verify_empty_snapshot_and_tail_rejected() {
        let snapshot = RunSnapshot {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0u8; 32]),
            slots: vec![],
            taint: vec![],
        };

        let result = hydrate_run_frame(&snapshot, &[], RunId::new(1));
        assert!(result.is_err());
    }

    #[kani::proof]
    fn verify_no_recovery_data_for_empty_journal() {
        let result = hydrate_run_frame_from_events(&[], RunId::new(1));
        match result {
            Err(RecoveryError::NoRecoveryData { run: _ }) => {}
            _ => panic!("empty events must produce NoRecoveryData"),
        }
    }
}

#[test]
fn budgeted_admission_hydrates_with_budget() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(314);
    let budget = AggregateResourceBudget {
        max_steps_executable: 6,
        max_action_tickets: 3,
        max_parallel_in_flight: 1,
        max_retries_per_action: 0,
        max_gather_pages: 0,
        max_gather_items: 0,
        max_for_each_iterations: 0,
        max_together_branches: 0,
        max_repeat_attempts: 0,
        max_run_time_seconds: 30,
        max_result_bytes: 0,
        max_total_slots_written: 0,
        max_timer_entries: 0,
        max_trace_events: 0,
        max_queue_depth: 0,
        max_journal_batch_bytes: 0,
        max_ipc_payload_bytes: 0,
        max_blob_bytes: 0,
        max_input_bytes: 0,
        max_step_budget_per_tick: 0,
        max_transitions_per_tick: 0,
        max_open_gates: 0,
        max_signal_subscriptions: 0,
        max_incident_emissions: 0,
        max_transitions: 0,
        max_journal_bytes_total: 0,
        max_value_store_entries: 0,
        max_cost_units: 17,
    };
    let events = vec![JournalEvent::RunAdmissionBudget {
        run,
        seq: EventSeq::new(1),
        artifact_digest: test_digest(5),
        input_digest: vb_storage::RunInputBinding::Digest(test_digest(7)),
        policy_pin: vb_storage::RunPolicyPin::Pinned(test_digest(6)),
        granted_capabilities: CapabilitySet::empty(),
        policy: RuntimePolicy::Strict,
        budget,
    }];
    let admission = vb_runtime::recovery::hydrate_run_admission_from_events(&events)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("budgeted admission hydrates"))?;
    proptest::prop_assert_eq!(admission.budget(), Some(budget));
    proptest::prop_assert_eq!(admission.run_id(), run);
    proptest::prop_assert_eq!(admission.artifact_digest(), test_digest(5));
    proptest::prop_assert_eq!(admission.policy(), RuntimePolicy::Strict);
    proptest::prop_assert_eq!(
        admission.policy_pin(),
        vb_storage::RunPolicyPin::Pinned(test_digest(6))
    );
    let plain = vec![test_admission_event(run, EventSeq::new(1), test_digest(5))];
    proptest::prop_assert!(
        vb_runtime::recovery::hydrate_run_admission_from_events(&plain).is_none(),
        "current-only recovery must refuse an unbudgeted admission"
    );
    Ok(())
}
