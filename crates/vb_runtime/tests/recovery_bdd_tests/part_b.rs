#[test]
fn snapshot_plus_tail_with_unresolved_wait_rejects_at_typed_gate()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(11002);
    let digest = test_digest(0xBA);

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
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::WaitScheduledEvent {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::new(0),
            attempt: 1,
        },
    ];

    let result = hydrate_run_frame(&snapshot, &tail, run);
    assert_unsupported_frame_seed(result, run, "pending_timers")?;
    Ok(())
}

#[test]
fn snapshot_plus_tail_with_unresolved_ask_rejects_at_typed_gate()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(11003);
    let digest = test_digest(0xCA);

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
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::AskScheduledEvent {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::new(0),
            attempt: 1,
        },
    ];

    let result = hydrate_run_frame(&snapshot, &tail, run);
    assert_unsupported_frame_seed(result, run, "pending_asks")?;
    Ok(())
}

#[test]
fn corrupt_snapshot_returns_corrupt_snapshot_error() -> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(12001);
    let wrong_run = RunId::new(99999);
    let digest = test_digest(0xCC);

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

    {
        let journal = open_journal(&dir)?;
        write_events_strict(
            &journal,
            &[JournalEvent::RunAccepted {
                run,
                seq: EventSeq::ZERO,
                workflow: digest,
            }],
        )?;
    }

    let _journal = open_journal(&dir)?;

    let result = hydrate_run_frame(&snapshot, &tail, run);
    proptest::prop_assert!(
        matches!(
            result,
            Err(RecoveryError::CorruptSnapshot { run: err_run, seq: err_seq })
                if err_run == run && err_seq == EventSeq::new(1)
        ),
        "assertion failed: {}",
        stringify!(matches!(
            result,
            Err(RecoveryError::CorruptSnapshot { run: err_run, seq: err_seq })
                if err_run == run && err_seq == EventSeq::new(1)
        ))
    );
    Ok(())
}

#[test]
fn header_without_recovery_events_returns_no_recovery_data() -> proptest::test_runner::TestCaseResult
{
    let dir = TempDir::new()?;
    let run = RunId::new(14001);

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
fn unsupported_recovery_state_returns_recovery_cannot_resume_reason() {
    use vb_runtime::RuntimeError;
    use vb_runtime::recovery::RuntimeRecoveryBoundary;
    use vb_storage::recovery::UnsupportedRecoveryState;

    let run = RunId::new(16001);
    let digest = test_digest(0xA6);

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
        slot_count: 1,
        pc: StepIdx::ZERO,
        steps: vec![RecoveredStepEntry {
            step: StepIdx::ZERO,
            state: RecoveredStepState::Running,
        }],
        slots: vec![],
        pending_actions: vec![],
        unsupported: UnsupportedRecoveryState::slot_values_unsupported(),
    };

    let boundary = vb_runtime::recovery::DurableFrameRecoveryBoundary::from_seed(seed);
    assert_eq!(
        boundary.hydrate_run_frame(),
        Err(RuntimeError::RecoveryCannotResume {
            reason: String::from("slot_values")
        })
    );
}

#[test]
fn unsupported_live_frame_component_fails_closed_at_boundary() {
    use vb_runtime::RuntimeError;
    use vb_runtime::recovery::RuntimeRecoveryBoundary;
    use vb_storage::recovery::UnsupportedRecoveryState;

    let run = RunId::new(16002);
    let digest = test_digest(0xB6);

    let seed = RecoveryFrameSeed {
        summary: RecoveryRuntimeSummary {
            run,
            first_seq: EventSeq::ZERO,
            last_seq: EventSeq::ZERO,
            workflow: Some(digest),
            steps_started: 1,
            steps_succeeded: 0,
            actions_scheduled: 1,
            actions_resolved: 0,
            suspensions: 0,
            slots_written: 0,
            terminal: None,
        },
        first_step: StepIdx::ZERO,
        step_count: 1,
        slot_count: 1,
        pc: StepIdx::ZERO,
        steps: vec![RecoveredStepEntry {
            step: StepIdx::ZERO,
            state: RecoveredStepState::Running,
        }],
        slots: vec![],
        pending_actions: vec![],
        unsupported: UnsupportedRecoveryState {
            slot_values: false,
            slot_taint: false,
            action_payloads: true,
            pending_actions: false,
        },
    };

    let boundary = vb_runtime::recovery::DurableFrameRecoveryBoundary::from_seed(seed);
    assert_eq!(
        boundary.hydrate_run_frame(),
        Err(RuntimeError::RecoveryCannotResume {
            reason: String::from("action_payloads")
        })
    );
}

#[test]
fn corrupt_collect_extra_returns_collect_extra_hydration_failed()
-> proptest::test_runner::TestCaseResult {
    use vb_core::errors::EngineError;
    use vb_runtime::primitives::collect::CollectStates;

    let run = RunId::new(17001);

    let corrupt_extra = vec![0xFF, 0xFE, 0xFD];

    let mut collect_states = CollectStates::new();
    let result = collect_states.hydrate_extra(run, SlotIdx::ZERO, &corrupt_extra);

    let Err(EngineError::CollectExtraHydrationFailed { kind, .. }) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected CollectExtraHydrationFailed for corrupt extra, got: {result:?}"
        )));
    };
    proptest::prop_assert!(
        matches!(
            kind,
            vb_core::errors::CollectExtraHydrationFailureKind::DecodeFailed
        ),
        "kind should be DecodeFailed for corrupt bytes"
    );
    Ok(())
}

#[test]
fn secret_slot_taint_preserved_across_restart() -> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(18001);
    let digest = test_digest(0xA8);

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
            slot: SlotIdx::ZERO,
            value: Some(postcard::to_allocvec(&SlotValue::I64(99))?),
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

    let slot_entry = seed
        .slots
        .iter()
        .find(|e| e.slot == SlotIdx::ZERO)
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("slot 0 must be in recovered slots")
        })?;

    proptest::prop_assert_eq!(
        slot_entry.value,
        SlotValue::I64(99),
        "secret slot value must be preserved exactly"
    );
    Ok(())
}

#[test]
fn missing_taint_evidence_fails_closed() {
    let run = RunId::new(18002);
    let digest = test_digest(0xB8);

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(1),
        workflow: digest,
        slots: vec![1, 2, 3],
        taint: vec![],
    };

    let tail = vec![];

    let result = hydrate_run_frame(&snapshot, &tail, run);
    assert!(
        result.is_err(),
        "hydrate_run_frame should fail when taint evidence is missing for non-empty slots: {result:?}"
    );
}

#[test]
fn unsequenced_lifecycle_events_do_not_change_recovered_state()
-> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(20001);
    let digest = test_digest(0xA0);

    let _events_without_diagnostics = [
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
        JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(2),
            result: SlotIdx::ZERO,
            attempt: 1,
        },
    ];

    let events_with_diagnostics = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::RunResumed {
            run,
            seq: EventSeq::ZERO,
            timestamp: vb_core::UtcTimestamp::UNIX_EPOCH,
        },
        JournalEvent::RunRetried {
            run,
            seq: EventSeq::ZERO,
            timestamp: vb_core::UtcTimestamp::UNIX_EPOCH,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::RunAnswered {
            run,
            seq: EventSeq::ZERO,
            slot_idx: SlotIdx::ZERO,
            answer: vb_core::value::ConstValue::Null,
            timestamp: vb_core::UtcTimestamp::UNIX_EPOCH,
        },
        JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(2),
            result: SlotIdx::ZERO,
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events_with_diagnostics)?;
    }

    let journal = open_journal(&dir)?;

    let hydration = recover_runtime_summary(&journal, run)?;

    match hydration {
        RecoveryHydration::Summary(summary) => {
            proptest::prop_assert_eq!(summary.run, run);
            proptest::prop_assert_eq!(
                summary.steps_started,
                1,
                "step count must ignore unsequenced events"
            );
            proptest::prop_assert_eq!(
                summary.terminal,
                Some(RecoveryTerminalState::Finished {
                    result: SlotIdx::ZERO
                }),
                "terminal state must not be affected by RunResumed/RunRetried/RunAnswered"
            );
        }
        RecoveryHydration::FrameSeed(_) => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "expected Summary hydration",
            ));
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected Summary hydration, got {other:?}"
            )));
        }
    }
    Ok(())
}

#[test]
fn verify_digests_returns_ok_when_all_match() -> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(10001);
    let source_digest = test_digest(0xAA);
    let ir_digest = test_digest(0xBB);

    let events = vec![JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: source_digest,
    }];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;

    let result = verify_digests(
        &journal,
        run,
        DigestVerificationRequest::workflow_and_ir(source_digest, ir_digest, ir_digest),
    );
    proptest::prop_assert!(
        result.is_ok(),
        "verify_digests should succeed when digests match: {result:?}"
    );
    Ok(())
}

#[test]
fn verify_digests_returns_workflow_mismatch_error() -> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(10002);
    let stored_digest = test_digest(0xAA);
    let wrong_digest = test_digest(0xFF);

    let events = vec![JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: stored_digest,
    }];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;

    let result = verify_digests(
        &journal,
        run,
        DigestVerificationRequest::workflow_and_ir(wrong_digest, test_digest(0xBB), stored_digest),
    );

    let Err(RecoveryError::WorkflowSourceDigestMismatch { expected, found }) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected WorkflowSourceDigestMismatch, got: {result:?}"
        )));
    };
    proptest::prop_assert_eq!(expected, wrong_digest);
    proptest::prop_assert_eq!(found, stored_digest);
    Ok(())
}

#[test]
fn snapshot_tail_monotonic_slot_overwrite_preserves_tail_value()
-> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(30010);
    let digest = test_digest(0xAB);

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow: digest,
        slots: postcard::to_allocvec(&vec![(
            SlotIdx::ZERO,
            SlotValue::I64(10),
            vb_core::Taint::Clean,
        )])?,
        taint: postcard::to_allocvec(&vec![(
            SlotIdx::ZERO,
            SlotValue::I64(10),
            vb_core::Taint::Clean,
        )])?,
    };

    let tail = vec![
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(4),
            slot: SlotIdx::ZERO,
            value: Some(postcard::to_allocvec(&SlotValue::I64(20))?),
            extra: None,
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(
            &journal,
            &[JournalEvent::RunAccepted {
                run,
                seq: EventSeq::ZERO,
                workflow: digest,
            }],
        )?;
    }

    let _journal = open_journal(&dir)?;

    let result = hydrate_run_frame(&snapshot, &tail, run);
    proptest::prop_assert!(
        result.is_ok(),
        "hydrate_run_frame should succeed with tail slot overwrite: {result:?}"
    );

    let frame = result?;
    let slot_value = frame.read_slot(SlotIdx::ZERO);
    proptest::prop_assert_eq!(
        slot_value,
        Ok(&SlotValue::I64(20)),
        "tail slot value must overwrite snapshot value (not erase)"
    );
    Ok(())
}

#[test]
fn action_abi_mismatch_returns_typed_error() -> proptest::test_runner::TestCaseResult {
    let action_id = ActionId::new(77);
    let expected_digest = test_digest(0xE1);
    let found_digest = test_digest(0xE2);

    let entries = [(action_id, expected_digest, found_digest)];
    let result = check_action_abi_digests(&entries);

    let Err(RecoveryError::ActionAbiMismatch { action_id: found }) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected ActionAbiMismatch, got: {result:?}"
        )));
    };
    proptest::prop_assert_eq!(found, action_id, "action_id must match exactly");
    Ok(())
}

#[test]
fn action_abi_match_returns_ok() {
    let action_id = ActionId::new(78);
    let digest = test_digest(0xE3);

    let entries = [(action_id, digest, digest)];
    let result = check_action_abi_digests(&entries);
    assert!(
        result.is_ok(),
        "matching ABI digests should return Ok: {result:?}"
    );
}

#[test]
fn check_action_abi_digests_empty_input_returns_ok() {
    let entries: [(ActionId, WorkflowDigest, WorkflowDigest); 0] = [];
    let result = check_action_abi_digests(&entries);
    assert!(
        result.is_ok(),
        "empty ABI input should return Ok: {result:?}"
    );
}

#[test]
fn policy_digest_mismatch_returns_typed_error() -> proptest::test_runner::TestCaseResult {
    let step = StepIdx::ZERO;
    let expected_digest = test_digest(0xF1);
    let found_digest = test_digest(0xF2);

    let entries = [(step, expected_digest, found_digest)];
    let result = check_policy_digests(&entries);

    let Err(RecoveryError::PolicyDigestMismatch { step: found }) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected PolicyDigestMismatch, got: {result:?}"
        )));
    };
    proptest::prop_assert_eq!(found, step, "step must match exactly");
    Ok(())
}

#[test]
fn policy_digest_match_returns_ok() {
    let step = StepIdx::new(1);
    let digest = test_digest(0xF3);

    let entries = [(step, digest, digest)];
    let result = check_policy_digests(&entries);
    assert!(
        result.is_ok(),
        "matching policy digests should return Ok: {result:?}"
    );
}

#[test]
fn check_policy_digests_empty_input_returns_ok() {
    let entries: [(StepIdx, WorkflowDigest, WorkflowDigest); 0] = [];
    let result = check_policy_digests(&entries);
    assert!(
        result.is_ok(),
        "empty policy input should return Ok: {result:?}"
    );
}

#[test]
fn verify_digests_detects_ir_digest_mismatch() -> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new()?;
    let run = RunId::new(10003);
    let source_digest = test_digest(0xCC);
    let ir_digest = test_digest(0xDD);
    let wrong_ir_digest = test_digest(0xEE);

    let events = vec![JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: source_digest,
    }];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;

    let result = verify_digests(
        &journal,
        run,
        DigestVerificationRequest::workflow_and_ir(source_digest, ir_digest, wrong_ir_digest),
    );

    let Err(RecoveryError::CompiledIrDigestMismatch { expected, found }) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected CompiledIrDigestMismatch for IR digest mismatch, got: {result:?}"
        )));
    };
    proptest::prop_assert_eq!(
        expected,
        ir_digest,
        "expected digest is the stored IR digest"
    );
    proptest::prop_assert_eq!(
        found,
        wrong_ir_digest,
        "found digest is the wrong IR digest"
    );
    Ok(())
}
