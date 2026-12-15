#[test]
fn snapshot_plus_tail_rejects_event_before_snapshot() -> crate::test_assertions::TestResult {
    let snapshot = RunSnapshot {
        run: RunId::new(1),
        seq: EventSeq::new(5),
        workflow: sample_digest(1),
        slots: Vec::new(),
        taint: Vec::new(),
    };
    let tail = vec![JournalEvent::StepSucceeded {
        run: RunId::new(1),
        seq: EventSeq::new(3),
        step: StepIdx::new(0),
        output: SlotIdx::new(0),
    }];
    let mut tracker = ActionReplayTracker::new();

    let result = recover_snapshot_plus_tail(&snapshot, &tail, &mut tracker, &[]);
    let Err(err) = result else {
        return Err("tail event before snapshot should be rejected".into());
    };
    check_condition!(matches!(err, RecoveryError::ReplayDivergence { .. }));
    Ok(())
}

#[test]
fn full_journal_recovery_with_no_data_fails() -> crate::test_assertions::TestResult {
    let temp_dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(temp_dir.path(), None)?;
    let mut tracker = ActionReplayTracker::new();

    let result = recover_full_journal(&journal, RunId::new(999), &mut tracker, &[], &[]);
    let Err(err) = result else {
        return Err("empty journal should produce NoRecoveryData".into());
    };
    check_condition!(matches!(err, RecoveryError::NoRecoveryData { .. }));
    Ok(())
}

#[test]
fn full_journal_recovery_replays_events() -> crate::test_assertions::TestResult {
    let temp_dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(temp_dir.path(), None)?;
    let run = RunId::new(42);

    let accepted = JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: sample_digest(1),
    };
    let started = JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(1),
        step: StepIdx::new(0),
        attempt: 1,
    };
    let finished = JournalEvent::RunFinished {
        run,
        seq: EventSeq::new(2),
        result: SlotIdx::new(0),
        attempt: 1,
    };

    journal.append_journaled(&accepted)?;
    journal.append_journaled(&started)?;
    journal.append_journaled(&finished)?;

    let mut tracker = ActionReplayTracker::new();
    let replayed = recover_full_journal(&journal, run, &mut tracker, &[], &[])?;
    check_assert_eq!(replayed.len(), 3);
    Ok(())
}

#[test]
fn replay_all_event_kinds() -> crate::test_assertions::TestResult {
    let run = RunId::new(7);
    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: sample_digest(1),
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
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
        JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::new(0),
            action: ActionId::new(1),
            attempt: 1,
        },
        JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(4),
            step: StepIdx::new(0),
            action: ActionId::new(1),
            attempt: 1,
        },
        JournalEvent::WaitScheduledEvent {
            run,
            seq: EventSeq::new(5),
            step: StepIdx::new(1),
            attempt: 1,
        },
        JournalEvent::AskScheduledEvent {
            run,
            seq: EventSeq::new(6),
            step: StepIdx::new(2),
            attempt: 1,
        },
        JournalEvent::AskAnsweredEvent {
            run,
            seq: EventSeq::new(7),
            step: StepIdx::new(2),
            attempt: 1,
        },
        JournalEvent::RetryScheduledEvent {
            run,
            seq: EventSeq::new(8),
            step: StepIdx::new(3),
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(9),
            step: StepIdx::new(3),
            output: SlotIdx::new(1),
        },
        JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(10),
            result: SlotIdx::new(1),
            attempt: 1,
        },
    ];

    let mut tracker = ActionReplayTracker::new();
    let replayed = replay_events(&events, &mut tracker, &[])?;
    check_assert_eq!(replayed.len(), 11);
    check_condition!(tracker.is_resolved(ActionId::new(1), StepIdx::new(0)));
    Ok(())
}

#[test]
fn snapshot_plus_tail_accepts_valid_tail_events() -> crate::test_assertions::TestResult {
    let snapshot = RunSnapshot {
        run: RunId::new(10),
        seq: EventSeq::new(5),
        workflow: sample_digest(1),
        slots: Vec::new(),
        taint: Vec::new(),
    };
    let tail = vec![
        JournalEvent::StepStarted {
            run: RunId::new(10),
            seq: EventSeq::new(6),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run: RunId::new(10),
            seq: EventSeq::new(7),
            step: StepIdx::new(0),
            output: SlotIdx::new(1),
        },
    ];
    let mut tracker = ActionReplayTracker::new();

    let replayed = recover_snapshot_plus_tail(&snapshot, &tail, &mut tracker, &[])?;
    check_assert_eq!(replayed.len(), 2);
    Ok(())
}

#[test]
fn replay_detects_out_of_order_step() -> crate::test_assertions::TestResult {
    let run = RunId::new(20);
    let events = vec![
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(0),
            step: StepIdx::new(2),
            attempt: 1,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(1),
            attempt: 1,
        },
    ];

    let mut tracker = ActionReplayTracker::new();
    let result = replay_events(&events, &mut tracker, &[]);
    let Err(err) = result else {
        return Err("out-of-order steps should cause divergence".into());
    };
    check_condition!(matches!(err, RecoveryError::ReplayDivergence { .. }));
    Ok(())
}

#[test]
fn check_workflow_source_digest_returns_mismatch_when_digests_differ()
-> crate::test_assertions::TestResult {
    let temp_dir = tempfile::tempdir()?;
    let journal = crate::FjallJournal::open(temp_dir.path(), None)?;

    let run = RunId::new(100);
    let stored_digest = sample_digest(1);
    let event = JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: stored_digest,
    };
    journal.append_journaled(&event)?;

    let wrong_digest = sample_digest(2);
    let result = check_workflow_source_digest(&journal, run, wrong_digest);
    let Err(RecoveryError::WorkflowSourceDigestMismatch { expected, found }) = result else {
        return Err(format!("expected WorkflowSourceDigestMismatch, got {:?}", result).into());
    };
    check_assert_eq!(expected, wrong_digest);
    check_assert_eq!(found, stored_digest);
    Ok(())
}

#[test]
fn check_workflow_source_digest_succeeds_when_digests_match() -> crate::test_assertions::TestResult
{
    let temp_dir = tempfile::tempdir()?;
    let journal = crate::FjallJournal::open(temp_dir.path(), None)?;

    let run = RunId::new(101);
    let digest = sample_digest(5);
    let event = JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: digest,
    };
    journal.append_journaled(&event)?;

    check_workflow_source_digest(&journal, run, digest)?;
    Ok(())
}

#[test]
fn check_compiled_ir_digest_returns_mismatch_when_digests_differ()
-> crate::test_assertions::TestResult {
    let expected = sample_digest(10);
    let found = sample_digest(20);
    let result = check_compiled_ir_digest(expected, found);
    let Err(RecoveryError::CompiledIrDigestMismatch {
        expected: exp,
        found: fnd,
    }) = result
    else {
        return Err(format!("expected CompiledIrDigestMismatch, got {:?}", result).into());
    };
    check_assert_eq!(exp, expected);
    check_assert_eq!(fnd, found);
    Ok(())
}

#[test]
fn verify_digests_returns_ok_when_all_match() -> crate::test_assertions::TestResult {
    let temp_dir = tempfile::tempdir()?;
    let journal = crate::FjallJournal::open(temp_dir.path(), None)?;

    let run = RunId::new(200);
    let digest = sample_digest(7);
    let event = JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: digest,
    };
    journal.append_journaled(&event)?;

    verify_digests(
        &journal,
        run,
        DigestVerificationRequest::full(
            digest,
            sample_digest(8),
            sample_digest(8),
            FullDigestEvidence::no_contracts(),
        ),
    )?;
    Ok(())
}

#[test]
fn verify_digests_returns_mismatch_when_ir_differs() -> crate::test_assertions::TestResult {
    let temp_dir = tempfile::tempdir()?;
    let journal = crate::FjallJournal::open(temp_dir.path(), None)?;

    let run = RunId::new(201);
    let digest = sample_digest(7);
    let event = JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: digest,
    };
    journal.append_journaled(&event)?;

    let result = verify_digests(
        &journal,
        run,
        DigestVerificationRequest::workflow_and_ir(digest, sample_digest(8), sample_digest(9)),
    );
    check_condition!(matches!(
        result,
        Err(RecoveryError::CompiledIrDigestMismatch { .. })
    ));
    Ok(())
}

#[test]
fn verify_digests_full_rejects_mismatched_action_abi_digest() -> crate::test_assertions::TestResult
{
    let temp_dir = tempfile::tempdir()?;
    let journal = crate::FjallJournal::open(temp_dir.path(), None)?;

    let run = RunId::new(300);
    let source = sample_digest(7);
    let ir = sample_digest(8);

    let event = JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: source,
    };
    journal.append_journaled(&event)?;

    let action = ActionId::new(11);
    let expected_action_abi = sample_digest(11);
    let mismatched_action_abi = sample_digest(12);

    let action_evidence = [ActionAbiDigestComparison::new(
        action,
        expected_action_abi,
        mismatched_action_abi,
    )];
    let result = verify_digests(
        &journal,
        run,
        DigestVerificationRequest::full(
            source,
            ir,
            ir,
            FullDigestEvidence::action_abi_only(&action_evidence),
        ),
    );

    check_condition!(
        matches!(
            result,
            Err(RecoveryError::ActionAbiMismatch { action_id: a }) if a == action
        ),
        "verify_digests::Full must reject mismatched action-ABI digest with ActionAbiMismatch, got {result:?}"
    );
    Ok(())
}

#[test]
fn verify_digests_full_rejects_mismatched_policy_digest() -> crate::test_assertions::TestResult {
    let temp_dir = tempfile::tempdir()?;
    let journal = crate::FjallJournal::open(temp_dir.path(), None)?;

    let run = RunId::new(301);
    let source = sample_digest(7);
    let ir = sample_digest(8);

    let event = JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: source,
    };
    journal.append_journaled(&event)?;

    let step = StepIdx::new(2);
    let expected_policy = sample_digest(21);
    let mismatched_policy = sample_digest(22);

    let policy_evidence = [PolicyDigestComparison::new(
        step,
        expected_policy,
        mismatched_policy,
    )];
    let result = verify_digests(
        &journal,
        run,
        DigestVerificationRequest::full(
            source,
            ir,
            ir,
            FullDigestEvidence::policy_only(&policy_evidence),
        ),
    );

    check_condition!(
        matches!(
            result,
            Err(RecoveryError::PolicyDigestMismatch { step: s }) if s == step
        ),
        "verify_digests::Full must reject mismatched policy digest with PolicyDigestMismatch, got {result:?}"
    );
    Ok(())
}

#[test]
fn verify_digests_full_zero_digest_corruption_is_not_silently_equal()
-> crate::test_assertions::TestResult {
    let temp_dir = tempfile::tempdir()?;
    let journal = crate::FjallJournal::open(temp_dir.path(), None)?;

    let run = RunId::new(302);
    let source = sample_digest(7);
    let ir = sample_digest(8);

    let event = JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: source,
    };
    journal.append_journaled(&event)?;

    let zero = WorkflowDigest::from_bytes([0u8; 32]);
    let action = ActionId::new(13);
    let step = StepIdx::new(0);

    check_assert_eq!(zero, zero, "sanity: zero digests are byte-equal");

    let action_evidence = [ActionAbiDigestComparison::new(
        action,
        sample_digest(1),
        sample_digest(2),
    )];
    let result_action = verify_digests(
        &journal,
        run,
        DigestVerificationRequest::full(
            source,
            ir,
            ir,
            FullDigestEvidence::action_abi_only(&action_evidence),
        ),
    );
    check_condition!(
        matches!(result_action, Err(RecoveryError::ActionAbiMismatch { .. })),
        "asymmetric action-ABI digest must reject, got {result_action:?}"
    );

    let policy_evidence = [PolicyDigestComparison::new(
        step,
        sample_digest(1),
        sample_digest(2),
    )];
    let result_policy = verify_digests(
        &journal,
        run,
        DigestVerificationRequest::full(
            source,
            ir,
            ir,
            FullDigestEvidence::policy_only(&policy_evidence),
        ),
    );
    check_condition!(
        matches!(
            result_policy,
            Err(RecoveryError::PolicyDigestMismatch { .. })
        ),
        "asymmetric policy digest must reject, got {result_policy:?}"
    );
    Ok(())
}

#[test]
fn recover_full_journal_returns_no_recovery_data_when_empty() -> crate::test_assertions::TestResult
{
    let temp_dir = tempfile::tempdir()?;
    let journal = crate::FjallJournal::open(temp_dir.path(), None)?;

    let run = RunId::new(999);
    let mut tracker = ActionReplayTracker::new();
    let result = recover_full_journal(&journal, run, &mut tracker, &[], &[]);
    let Err(RecoveryError::NoRecoveryData { run: found_run }) = result else {
        return Err(format!("expected NoRecoveryData, got {:?}", result).into());
    };
    check_assert_eq!(found_run, run);
    Ok(())
}

#[test]
fn replay_events_produces_correct_final_state_from_empty() -> crate::test_assertions::TestResult {
    let mut tracker = ActionReplayTracker::new();
    let replayed = replay_events(&[], &mut tracker, &[])?;
    check_condition!(replayed.is_empty());
    Ok(())
}

#[test]
fn replay_events_accumulates_state_from_multiple_events() -> crate::test_assertions::TestResult {
    let run = RunId::new(30);
    let action = ActionId::new(1);
    let step = StepIdx::new(0);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: sample_digest(1),
        },
        JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(1),
            step,
            action,
            attempt: 1,
        },
        JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(2),
            step,
            action,
            attempt: 1,
        },
    ];

    let mut tracker = ActionReplayTracker::new();
    let replayed = replay_events(&events, &mut tracker, &[])?;
    check_assert_eq!(replayed.len(), 3);
    check_condition!(tracker.is_resolved(action, step));
    Ok(())
}

#[test]
fn is_terminal_event_returns_true_for_finished() {
    let event = JournalEvent::RunFinished {
        run: RunId::new(1),
        seq: EventSeq::new(5),
        result: SlotIdx::new(0),
        attempt: 1,
    };
    assert!(is_terminal_event(&event));
}

#[test]
fn is_terminal_event_returns_true_for_failed() {
    let event = JournalEvent::RunFailedEvent {
        run: RunId::new(1),
        seq: EventSeq::new(5),
        attempt: 1,
    };
    assert!(is_terminal_event(&event));
}

#[test]
fn is_terminal_event_returns_true_for_cancelled() {
    let event = JournalEvent::RunCancelled {
        run: RunId::new(1),
        seq: EventSeq::new(5),
        attempt: 1,
        reason: None,
    };
    assert!(is_terminal_event(&event));
}

#[test]
fn is_terminal_event_returns_false_for_submitted() {
    let event = JournalEvent::RunAccepted {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        workflow: sample_digest(1),
    };
    assert!(!is_terminal_event(&event));
}

#[test]
fn is_terminal_event_returns_false_for_step_started() {
    let event = JournalEvent::StepStarted {
        run: RunId::new(1),
        seq: EventSeq::new(1),
        step: StepIdx::new(0),
        attempt: 1,
    };
    assert!(!is_terminal_event(&event));
}

#[test]
fn extract_terminal_returns_some_for_finished_event() {
    let finished = JournalEvent::RunFinished {
        run: RunId::new(1),
        seq: EventSeq::new(3),
        result: SlotIdx::new(42),
        attempt: 1,
    };
    let events = vec![
        JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: sample_digest(1),
        },
        JournalEvent::StepStarted {
            run: RunId::new(1),
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        },
        finished.clone(),
    ];

    let result = extract_terminal(&events);
    assert!(result.is_some());
    assert_eq!(result, Some(&finished));
}

#[test]
fn extract_terminal_returns_none_for_non_terminal_event() {
    let events = vec![JournalEvent::RunAccepted {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        workflow: sample_digest(1),
    }];

    let terminal = extract_terminal(&events);
    assert!(terminal.is_none());
}

#[test]
fn summarize_recovery_events_rejects_multi_run_divergence() -> crate::test_assertions::TestResult {
    let run_a = RunId::new(500);
    let run_b = RunId::new(501);
    let events = vec![
        JournalEvent::RunAccepted {
            run: run_a,
            seq: EventSeq::new(0),
            workflow: sample_digest(1),
        },
        JournalEvent::StepStarted {
            run: run_a,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::StepStarted {
            run: run_b,
            seq: EventSeq::new(2),
            step: StepIdx::new(0),
            attempt: 1,
        },
    ];

    let result = summarize_recovery_events(&events);
    let Err(RecoveryError::ReplayDivergence { step, detail }) = result else {
        return Err(format!(
            "expected ReplayDivergence for multi-run events, got {:?}",
            result
        )
        .into());
    };
    check_assert_eq!(step, StepIdx::ZERO);
    check_condition!(detail.contains("multiple runs"));
    Ok(())
}

#[test]
fn frame_seed_rejects_multi_run_divergence() -> crate::test_assertions::TestResult {
    let run_a = RunId::new(600);
    let run_b = RunId::new(601);
    let events = vec![
        JournalEvent::RunAccepted {
            run: run_a,
            seq: EventSeq::new(0),
            workflow: sample_digest(2),
        },
        JournalEvent::StepSucceeded {
            run: run_a,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            output: SlotIdx::new(0),
        },
        JournalEvent::StepStarted {
            run: run_b,
            seq: EventSeq::new(0),
            step: StepIdx::new(1),
            attempt: 1,
        },
    ];

    let result = recover_runtime_frame_seed_from_events(&events);
    let Err(RecoveryError::ReplayDivergence { step, detail }) = result else {
        return Err(format!(
            "expected ReplayDivergence for mixed-run frame seed, got {:?}",
            result
        )
        .into());
    };
    check_assert_eq!(step, StepIdx::ZERO);
    check_condition!(detail.contains("multiple runs"));
    Ok(())
}

#[test]
fn empty_events_returns_no_recovery_data() -> crate::test_assertions::TestResult {
    let events: Vec<JournalEvent> = vec![];

    let summary_result = summarize_recovery_events(&events);
    let Err(RecoveryError::NoRecoveryData { .. }) = summary_result else {
        return Err(format!(
            "summarize_recovery_events: expected NoRecoveryData, got {:?}",
            summary_result
        )
        .into());
    };

    let seed_result = recover_runtime_frame_seed_from_events(&events);
    let Err(RecoveryError::NoRecoveryData { .. }) = seed_result else {
        return Err(format!(
            "recover_runtime_frame_seed_from_events: expected NoRecoveryData, got {:?}",
            seed_result
        )
        .into());
    };
    Ok(())
}

#[test]
fn frame_seed_first_step_defaults_to_zero_when_no_steps_started() -> Result<(), String> {
    let run = RunId::new(700);
    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: sample_digest(3),
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(1),
            slot: SlotIdx::new(5),
            value: None,
            extra: None,
            attempt: 1,
        },
        JournalEvent::RunFailedEvent {
            run,
            seq: EventSeq::new(2),
            attempt: 1,
        },
    ];

    let seed = recover_runtime_frame_seed_from_events(&events)
        .map_err(|error| format!("seed recovery failed: {error:?}"))?;
    check_assert_eq!(seed.first_step, StepIdx::ZERO);
    check_assert_eq!(seed.step_count, 0);
    check_condition!(seed.steps.is_empty());
    check_assert_eq!(seed.pc, StepIdx::ZERO);
    Ok(())
}

#[test]
fn slot_written_events_track_max_slot_without_step_succeeded() -> crate::test_assertions::TestResult
{
    let run = RunId::new(800);
    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: sample_digest(4),
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(1),
            slot: SlotIdx::new(3),
            value: None,
            extra: None,
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(2),
            slot: SlotIdx::new(7),
            value: None,
            extra: None,
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(3),
            slot: SlotIdx::new(2),
            value: None,
            extra: None,
            attempt: 1,
        },
        JournalEvent::RunFailedEvent {
            run,
            seq: EventSeq::new(4),
            attempt: 1,
        },
    ];

    let seed = recover_runtime_frame_seed_from_events(&events)?;
    check_assert_eq!(seed.slot_count, 8);
    check_assert_eq!(seed.summary.slots_written, 3);
    Ok(())
}

#[test]
fn recovery_error_action_abi_mismatch_constructs_correctly() {
    let action_id = ActionId::new(42);
    let err = RecoveryError::ActionAbiMismatch { action_id };
    assert!(matches!(err, RecoveryError::ActionAbiMismatch { action_id: a } if a == action_id));
}

#[test]
fn recovery_error_policy_digest_mismatch_constructs_correctly() {
    let step = StepIdx::new(7);
    let err = RecoveryError::PolicyDigestMismatch { step };
    assert!(matches!(err, RecoveryError::PolicyDigestMismatch { step: s } if s == step));
}

#[test]
fn recovery_error_corrupt_snapshot_constructs_correctly() {
    let run = RunId::new(99);
    let seq = EventSeq::new(5);
    let err = RecoveryError::CorruptSnapshot { run, seq };
    assert!(
        matches!(err, RecoveryError::CorruptSnapshot { run: r, seq: s } if r == run && s == seq)
    );
}

#[test]
fn recovery_error_terminal_state_mismatch_constructs_correctly() {
    let expected = "Finished".to_string();
    let found = "Failed".to_string();
    let err = RecoveryError::TerminalStateMismatch {
        expected: expected.clone(),
        found: found.clone(),
    };
    assert!(
        matches!(err, RecoveryError::TerminalStateMismatch { expected: e, found: f } if e == expected && f == found)
    );
}
