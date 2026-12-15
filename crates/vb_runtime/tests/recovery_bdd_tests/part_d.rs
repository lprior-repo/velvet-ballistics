#[test]
fn typed_rejection_hydrate_snapshot_tail_pending_actions_fails_closed()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(12001);
    let digest = test_digest(0xA1);
    let action = ActionId::new(0xAC);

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
        JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::new(0),
            action,
            attempt: 1,
        },
    ];

    let result = hydrate_run_frame(&snapshot, &tail, run);
    assert_unsupported_frame_seed(result, run, "pending_actions")?;
    Ok(())
}

#[test]
fn typed_rejection_hydrate_from_events_pending_actions_fails_closed()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(12002);
    let digest = test_digest(0xA2);
    let action = ActionId::new(0xAD);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::new(0),
            action,
            attempt: 1,
        },
    ];

    let result = hydrate_run_frame_from_events(&events, run);
    assert_unsupported_frame_seed(result, run, "pending_actions")?;
    Ok(())
}

#[test]
fn typed_rejection_hydrate_from_events_pending_timers_fails_closed()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(12003);
    let digest = test_digest(0xA3);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::WaitScheduledEvent {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::new(0),
            attempt: 1,
        },
    ];

    let result = hydrate_run_frame_from_events(&events, run);
    assert_unsupported_frame_seed(result, run, "pending_timers")?;
    Ok(())
}

#[test]
fn typed_rejection_hydrate_from_events_pending_asks_fails_closed()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(12004);
    let digest = test_digest(0xA4);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::AskScheduledEvent {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::new(0),
            attempt: 1,
        },
    ];

    let result = hydrate_run_frame_from_events(&events, run);
    assert_unsupported_frame_seed(result, run, "pending_asks")?;
    Ok(())
}

#[test]
fn typed_rejection_hydrate_from_events_slot_taint_fails_closed()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(12005);
    let digest = test_digest(0xA5);

    let legacy_extra: Vec<u8> = vec![0x01, 0x02, 0x03, 0x04];

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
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
            value: Some(postcard::to_allocvec(&SlotValue::I64(0))?),
            extra: Some(legacy_extra),
            attempt: 1,
        },
    ];

    let result = hydrate_run_frame_from_events(&events, run);
    assert_unsupported_frame_seed(result, run, "slot_taint")?;
    Ok(())
}

#[test]
fn typed_rejection_hydrate_from_events_workflow_missing_fails_closed()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(12006);
    let digest = test_digest(0xA6);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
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
            value: Some(postcard::to_allocvec(&SlotValue::I64(7))?),
            extra: None,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::new(0),
            output: SlotIdx::new(0),
        },
    ];

    let result = hydrate_run_frame_from_events(&events, run);
    assert_unsupported_frame_seed(result, run, "workflow_missing")?;
    Ok(())
}

#[test]
fn parametrized_mask_single_store_missing_yields_store_reason() {
    let state = RecoveryCannotResumeState::from_unsupported(UnsupportedRecoveryState::SUPPORTED)
        .mark_missing_components(MissingRunStateComponents::single(
            MissingRunStateComponent::Store,
        ));
    assert!(!state.is_resumable());
    assert_eq!(state.unsupported_reason(), "store_missing");
}

#[test]
fn parametrized_mask_single_action_attempts_missing_yields_action_attempts_reason() {
    let state = RecoveryCannotResumeState::from_unsupported(UnsupportedRecoveryState::SUPPORTED)
        .mark_missing_components(MissingRunStateComponents::single(
            MissingRunStateComponent::ActionAttempts,
        ));
    assert!(!state.is_resumable());
    assert_eq!(state.unsupported_reason(), "action_attempts_missing");
}

#[test]
fn parametrized_mask_single_admission_missing_yields_admission_reason() {
    let state = RecoveryCannotResumeState::from_unsupported(UnsupportedRecoveryState::SUPPORTED)
        .mark_missing_components(MissingRunStateComponents::single(
            MissingRunStateComponent::Admission,
        ));
    assert!(!state.is_resumable());
    assert_eq!(state.unsupported_reason(), "admission_missing");
}

#[test]
fn parametrized_mask_single_collect_states_missing_yields_collect_states_reason() {
    let state = RecoveryCannotResumeState::from_unsupported(UnsupportedRecoveryState::SUPPORTED)
        .mark_missing_components(MissingRunStateComponents::single(
            MissingRunStateComponent::CollectStates,
        ));
    assert!(!state.is_resumable());
    assert_eq!(state.unsupported_reason(), "collect_states_missing");
}

#[test]
fn parametrized_mask_single_action_contracts_missing_yields_action_contracts_reason() {
    let state = RecoveryCannotResumeState::from_unsupported(UnsupportedRecoveryState::SUPPORTED)
        .mark_missing_components(MissingRunStateComponents::single(
            MissingRunStateComponent::ActionContracts,
        ));
    assert!(!state.is_resumable());
    assert_eq!(state.unsupported_reason(), "action_contracts_missing");
}

#[test]
fn parametrized_mask_single_action_abi_digests_missing_yields_action_abi_digests_reason() {
    let state = RecoveryCannotResumeState::from_unsupported(UnsupportedRecoveryState::SUPPORTED)
        .mark_missing_components(MissingRunStateComponents::single(
            MissingRunStateComponent::ActionAbiDigests,
        ));
    assert!(!state.is_resumable());
    assert_eq!(state.unsupported_reason(), "action_abi_digests_missing");
}

#[test]
fn parametrized_mask_single_workflow_missing_yields_workflow_reason() {
    let state = RecoveryCannotResumeState::from_unsupported(UnsupportedRecoveryState::SUPPORTED)
        .mark_missing_components(MissingRunStateComponents::single(
            MissingRunStateComponent::Workflow,
        ));
    assert!(!state.is_resumable());
    assert_eq!(state.unsupported_reason(), "workflow_missing");
}

#[test]
fn parametrized_mask_all_yields_workflow_reason_due_to_priority_order() {
    let state = RecoveryCannotResumeState::from_unsupported(UnsupportedRecoveryState::SUPPORTED)
        .mark_missing_components(MissingRunStateComponents::ALL);
    assert!(!state.is_resumable());
    assert_eq!(state.unsupported_reason(), "workflow_missing");
}

#[test]
fn parametrized_mask_none_yields_resumable() {
    let state = RecoveryCannotResumeState::from_unsupported(UnsupportedRecoveryState::SUPPORTED)
        .mark_missing_components(MissingRunStateComponents::NONE);
    assert!(state.is_resumable());
    assert_eq!(state.unsupported_reason(), "resumable");
}
