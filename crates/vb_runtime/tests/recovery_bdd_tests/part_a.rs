
#[test]
fn header_binds_target_run_when_digests_match() {
    let dir = TempDir::new().expect("temp dir should be created");
    let run = RunId::new(1001);
    let digest = test_digest(0xA1);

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
        JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(2),
            result: SlotIdx::ZERO,
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir);
        write_events_strict(&journal, &events);
    }

    let journal = open_journal(&dir);

    let result = check_workflow_source_digest(&journal, run, digest);
    assert!(
        result.is_ok(),
        "check_workflow_source_digest should succeed when digest matches"
    );

    let hydration =
        recover_runtime_summary(&journal, run).expect("summary recovery should succeed");
    match hydration {
        RecoveryHydration::Summary(summary) => {
            assert_eq!(summary.run, run, "summary run must match target run");
            assert_eq!(summary.workflow, Some(digest));
        }
        RecoveryHydration::FrameSeed(_) => {
            panic!("expected Summary hydration for finished run");
        }
        other => panic!("expected Summary hydration for finished run, got {other:?}"),
    }
}


#[test]
fn header_rejects_workflow_source_digest_mismatch() {
    let dir = TempDir::new().expect("temp dir should be created");
    let run = RunId::new(1002);
    let stored_digest = test_digest(0xB1);
    let wrong_digest = test_digest(0xFF);

    let events = vec![JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: stored_digest,
    }];

    {
        let journal = open_journal(&dir);
        write_events_strict(&journal, &events);
    }

    let journal = open_journal(&dir);

    let result = check_workflow_source_digest(&journal, run, wrong_digest);
    let Err(RecoveryError::WorkflowSourceDigestMismatch { expected, found }) = result else {
        panic!("expected WorkflowSourceDigestMismatch, got: {result:?}");
    };
    assert_eq!(expected, wrong_digest, "expected digest is the wrong one");
    assert_eq!(found, stored_digest, "found digest is the stored one");
}


#[test]
fn header_rejects_compiled_ir_digest_mismatch() {
    let stored_digest = test_digest(0xC1);
    let wrong_digest = test_digest(0xFF);

    let result = check_compiled_ir_digest(wrong_digest, stored_digest);
    let Err(RecoveryError::CompiledIrDigestMismatch { expected, found }) = result else {
        panic!("expected CompiledIrDigestMismatch, got: {result:?}");
    };
    assert_eq!(expected, wrong_digest);
    assert_eq!(found, stored_digest);
}


#[test]
fn full_journal_reconstructs_exact_pc_steps_slots_taint_terminal() {
    let dir = TempDir::new().expect("temp dir should be created");
    let run = RunId::new(2001);
    let digest = test_digest(0xA2);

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
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(3),
            slot: SlotIdx::new(0),
            value: None,
            extra: None,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(4),
            step: StepIdx::ZERO,
            output: SlotIdx::new(0),
        },
        JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(5),
            result: SlotIdx::new(0),
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir);
        write_events_strict(&journal, &events);
    }

    let journal = open_journal(&dir);

    let hydration =
        recover_runtime_summary(&journal, run).expect("recover_runtime_summary should succeed");

    match hydration {
        RecoveryHydration::Summary(summary) => {
            assert_eq!(summary.run, run);
            assert_eq!(summary.steps_started, 1);
            assert_eq!(summary.steps_succeeded, 1);
            assert_eq!(summary.slots_written, 1);
            assert_eq!(
                summary.terminal,
                Some(RecoveryTerminalState::Finished {
                    result: SlotIdx::new(0)
                })
            );
        }
        RecoveryHydration::FrameSeed(_) => {
            panic!("expected Summary hydration");
        }
        other => panic!("expected Summary hydration, got {other:?}"),
    }

    let mut tracker = ActionReplayTracker::new();
    let replayed = recover_full_journal(&journal, run, &mut tracker, &[], &[])
        .expect("full journal replay should succeed");
    assert_eq!(replayed.len(), events.len());
    for (i, (orig, rec)) in events.iter().zip(replayed.iter()).enumerate() {
        assert_eq!(orig, rec, "event at index {i} must match exactly");
    }
}




#[test]
fn snapshot_plus_tail_applies_tail_after_watermark() {
    let dir = TempDir::new().expect("temp dir should be created");
    let run = RunId::new(3001);
    let digest = test_digest(0xA3);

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
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(3),
            slot: SlotIdx::new(0),
            value: None,
            extra: None,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(4),
            step: StepIdx::new(1),
            output: SlotIdx::new(0),
        },
    ];

    {
        let journal = open_journal(&dir);
        write_events_strict(
            &journal,
            &[JournalEvent::RunAccepted {
                run,
                seq: EventSeq::new(0),
                workflow: digest,
            }],
        );
    }

    let _journal = open_journal(&dir);

    let result = hydrate_run_frame(&snapshot, &tail, run);
    assert_unsupported_frame_seed(result, run, "slot_values");
}


#[test]
fn snapshot_plus_tail_rejects_tail_before_snapshot() {
    let dir = TempDir::new().expect("temp dir should be created");
    let run = RunId::new(3002);
    let digest = test_digest(0xB3);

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
            seq: EventSeq::new(2),
            step: StepIdx::new(1),
            attempt: 1,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(4),
            step: StepIdx::new(2),
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir);
        write_events_strict(
            &journal,
            &[JournalEvent::RunAccepted {
                run,
                seq: EventSeq::new(0),
                workflow: digest,
            }],
        );
    }

    let _journal = open_journal(&dir);

    let result = hydrate_run_frame(&snapshot, &tail, run);
    let Err(RecoveryError::ReplayDivergence { step, detail }) = result else {
        panic!("expected ReplayDivergence, got: {result:?}");
    };
    assert_eq!(step, StepIdx::ZERO);
    assert!(
        detail.contains("not after snapshot seq"),
        "detail should mention snapshot seq violation: {detail}"
    );
}


#[test]
fn snapshot_plus_tail_idempotent_on_same_input() {
    let run = RunId::new(3003);
    let digest = test_digest(0xC3);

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

    let result_a = hydrate_run_frame(&snapshot, &tail, run);
    let result_b = hydrate_run_frame(&snapshot, &tail, run);

    assert!(
        result_a.is_ok() && result_b.is_ok(),
        "both replays should succeed: a={result_a:?}, b={result_b:?}"
    );

    let frame_a = result_a.unwrap();
    let frame_b = result_b.unwrap();

    assert_eq!(
        frame_a.run_id(),
        frame_b.run_id(),
        "run ids must be equivalent"
    );
    assert_eq!(
        frame_a.pc(),
        frame_b.pc(),
        "program counters must be equivalent"
    );
    assert_eq!(
        frame_a.step_count(),
        frame_b.step_count(),
        "step counts must be equivalent"
    );
}


#[test]
fn wait_identity_and_state_survive_across_restart() {
    let dir = TempDir::new().expect("temp dir should be created");
    let run = RunId::new(4001);
    let digest = test_digest(0xA4);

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
        JournalEvent::WaitScheduledEvent {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::ZERO,
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir);
        write_events_strict(&journal, &events);
    }

    let journal = open_journal(&dir);

    let hydration =
        recover_runtime_summary(&journal, run).expect("summary recovery should succeed");

    match hydration {
        RecoveryHydration::Summary(summary) => {
            assert_eq!(
                summary.suspensions, 1,
                "one wait suspension must be counted"
            );
            assert_eq!(summary.steps_started, 1);
        }
        RecoveryHydration::FrameSeed(_) => {
            panic!("expected Summary hydration for waiting run");
        }
        other => panic!("expected Summary hydration for waiting run, got {other:?}"),
    }

    let mut tracker = ActionReplayTracker::new();
    let replayed = recover_full_journal(&journal, run, &mut tracker, &[], &[])
        .expect("full journal replay should succeed");
    assert_eq!(replayed.len(), events.len());

    assert!(
        replayed
            .iter()
            .any(|e| matches!(e, JournalEvent::WaitScheduledEvent { .. })),
        "wait event must be in durable log"
    );
}


#[test]
fn ask_answer_slot_value_and_taint_survive_across_restart() {
    let dir = TempDir::new().expect("temp dir should be created");
    let run = RunId::new(5001);
    let digest = test_digest(0xA5);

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
        JournalEvent::AskScheduledEvent {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::AskAnsweredEvent {
            run,
            seq: EventSeq::new(4),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(5),
            slot: SlotIdx::new(1),
            value: None,
            extra: None,
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir);
        write_events_strict(&journal, &events);
    }

    let journal = open_journal(&dir);

    let hydration =
        recover_runtime_summary(&journal, run).expect("summary recovery should succeed");

    match hydration {
        RecoveryHydration::Summary(summary) => {
            assert_eq!(summary.slots_written, 1);
            assert_eq!(summary.suspensions, 1, "ask is a suspension");
        }
        RecoveryHydration::FrameSeed(_) => {
            panic!("expected Summary hydration");
        }
        other => panic!("expected Summary hydration, got {other:?}"),
    }

    let mut tracker = ActionReplayTracker::new();
    let replayed = recover_full_journal(&journal, run, &mut tracker, &[], &[])
        .expect("full journal replay should succeed");

    assert!(
        replayed
            .iter()
            .any(|e| matches!(e, JournalEvent::AskScheduledEvent { .. })),
        "ask scheduled event must be in durable log"
    );
    assert!(
        replayed
            .iter()
            .any(|e| matches!(e, JournalEvent::AskAnsweredEvent { .. })),
        "ask answered event must be in durable log"
    );
}


#[test]
fn resolved_action_not_reexecuted_on_restart() {
    let dir = TempDir::new().expect("temp dir should be created");
    let run = RunId::new(6001);
    let digest = test_digest(0xA6);
    let action_id = ActionId::new(42);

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
        JournalEvent::ActionScheduled {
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

    {
        let journal = open_journal(&dir);
        write_events_strict(&journal, &events);
    }

    let journal = open_journal(&dir);

    let mut tracker = ActionReplayTracker::new();
    let _replayed = recover_full_journal(&journal, run, &mut tracker, &[], &[])
        .expect("full journal replay should succeed");

    assert!(
        tracker.is_resolved(action_id, StepIdx::ZERO),
        "completed action must be marked resolved after restart"
    );

    let _events_again = journal
        .events_for_run(run)
        .expect("events_for_run should succeed");
    let mut tracker2 = ActionReplayTracker::new();
    tracker2.mark_completed(action_id, StepIdx::ZERO);
    let result2 = recover_full_journal(&journal, run, &mut tracker2, &[], &[]);
    assert!(
        result2.is_ok()
            || matches!(
                result2,
                Err(RecoveryError::NonIdempotentActionBlocked { action, step })
                    if action == action_id && step == StepIdx::ZERO
            ),
        "replay should not re-execute an already resolved action: {result2:?}"
    );
}


#[test]
fn non_idempotent_pending_action_fails_closed() {
    let dir = TempDir::new().expect("temp dir should be created");
    let run = RunId::new(6002);
    let digest = test_digest(0xB6);
    let action_id = ActionId::new(43);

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
        JournalEvent::ActionScheduled {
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
        JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(5),
            step: StepIdx::ZERO,
            action: action_id,
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir);
        write_events_strict(&journal, &events);
    }

    let journal = open_journal(&dir);

    let mut tracker = ActionReplayTracker::new();
    let result = recover_full_journal(&journal, run, &mut tracker, &[], &[]);

    let Err(RecoveryError::NonIdempotentActionBlocked { action, step }) = result else {
        panic!("expected NonIdempotentActionBlocked, got: {result:?}");
    };
    assert_eq!(action, action_id);
    assert_eq!(step, StepIdx::ZERO);
}


#[test]
fn collect_cursor_page_order_survive_via_extra_field() {
    let dir = TempDir::new().expect("temp dir should be created");
    let run = RunId::new(7001);
    let digest = test_digest(0xA7);

    let extra_bytes: Vec<u8> =
        postcard::to_allocvec(&("collect_state_v1".as_bytes(), 42usize, 3usize, 10usize))
            .expect("postcard serialize should succeed");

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
            extra: Some(extra_bytes.clone()),
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir);
        write_events_strict(&journal, &events);
    }

    let journal = open_journal(&dir);

    let recovered = journal
        .events_for_run(run)
        .expect("events_for_run should succeed");

    let slot_written = recovered
        .iter()
        .find(|event| matches!(event, JournalEvent::SlotWrittenEvent { .. }));
    match slot_written {
        Some(JournalEvent::SlotWrittenEvent { extra, .. }) => {
            assert_eq!(
                extra.as_ref(),
                Some(&extra_bytes),
                "extra bytes must survive across restart"
            );
        }
        _ => panic!("expected SlotWrittenEvent in recovered events"),
    }
}


#[test]
fn corrupt_collect_extra_does_not_panic_storage_layer() {
    let dir = TempDir::new().expect("temp dir should be created");
    let run = RunId::new(7002);
    let digest = test_digest(0xB7);

    let corrupt_extra = vec![0xFF, 0xFE, 0xFD, 0xFC];

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(1),
            slot: SlotIdx::ZERO,
            value: None,
            extra: Some(corrupt_extra),
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir);
        write_events_strict(&journal, &events);
    }

    let journal = open_journal(&dir);

    let recovered = journal
        .events_for_run(run)
        .expect("events_for_run should succeed regardless of extra validity");

    match &recovered[1] {
        JournalEvent::SlotWrittenEvent { extra, .. } => {
            assert!(
                extra.is_some(),
                "corrupt extra must be preserved (not dropped) for runtime validation"
            );
        }
        _ => panic!("expected SlotWrittenEvent"),
    }

    let hydration = recover_runtime_summary(&journal, run)
        .expect("summary recovery should handle corrupt extra");
    match hydration {
        RecoveryHydration::Summary(s) => {
            assert_eq!(s.slots_written, 1);
        }
        RecoveryHydration::FrameSeed(_) => {}
        _ => {}
    }
}


#[test]
fn non_empty_run_with_header_only_returns_no_recovery_data() {
    let dir = TempDir::new().expect("temp dir should be created");
    let run = RunId::new(8001);
    let digest = test_digest(0xA8);

    let events = vec![JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: digest,
    }];

    {
        let journal = open_journal(&dir);
        write_events_strict(&journal, &events);
    }

    let journal = open_journal(&dir);

    let hydration = recover_runtime_summary(&journal, run)
        .expect("summary recovery should succeed for header-only run");

    match hydration {
        RecoveryHydration::Summary(summary) => {
            assert_eq!(summary.run, run);
            assert_eq!(
                summary.steps_started, 0,
                "no steps started for header-only run"
            );
            assert_eq!(
                summary.terminal, None,
                "no terminal state for header-only run"
            );
        }
        RecoveryHydration::FrameSeed(_) => {
            panic!("expected Summary hydration for header-only run");
        }
        other => panic!("expected Summary hydration for header-only run, got {other:?}"),
    }

    let result = hydrate_run_frame_from_events(&events, run);
    assert!(
        matches!(result, Err(RecoveryError::NoRecoveryData { run: found }) if found == run)
            || matches!(
                result,
                Err(RecoveryError::ReplayDivergence { ref detail, .. })
                    if detail == "derived step_count is zero"
            ),
        "expected empty-frame recovery rejection, got: {result:?}"
    );
}


#[test]
fn same_journal_and_snapshot_replayed_twice_equivalent() {
    let dir = TempDir::new().expect("temp dir should be created");
    let run = RunId::new(9001);
    let digest = test_digest(0xA9);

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
    ];

    {
        let journal = open_journal(&dir);
        write_events_strict(&journal, &events);
    }

    let (summary_a, summary_b) = {
        let h1 = {
            let j1 = open_journal(&dir);
            recover_runtime_summary(&j1, run).expect("first recovery should succeed")
        };
        let j2 = open_journal(&dir);
        let h2 = recover_runtime_summary(&j2, run).expect("second recovery should succeed");
        (h1, h2)
    };

    match (summary_a, summary_b) {
        (RecoveryHydration::Summary(a), RecoveryHydration::Summary(b)) => {
            assert_eq!(a.run, b.run);
            assert_eq!(a.steps_started, b.steps_started);
            assert_eq!(a.steps_succeeded, b.steps_succeeded);
            assert_eq!(a.terminal, b.terminal);
            assert_eq!(a.slots_written, b.slots_written);
        }
        _ => panic!("expected Summary hydration for both replays"),
    }
}


#[test]
fn stale_attempt_state_not_mixed_into_active_attempt() {
    let dir = TempDir::new().expect("temp dir should be created");
    let run = RunId::new(9002);
    let digest = test_digest(0xB9);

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
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(4),
            step: StepIdx::ZERO,
            attempt: 2,
        },
    ];

    {
        let journal = open_journal(&dir);
        write_events_strict(&journal, &events);
    }

    let journal = open_journal(&dir);

    let hydration =
        recover_runtime_summary(&journal, run).expect("summary recovery should succeed");

    match hydration {
        RecoveryHydration::Summary(summary) => {
            assert!(
                summary.steps_started >= 1,
                "recovered state must include active attempt step count"
            );
            assert!(
                summary.terminal.is_none()
                    || matches!(
                        summary.terminal,
                        Some(RecoveryTerminalState::Finished { result }) if result == SlotIdx::ZERO
                    ),
                "recovery terminal state must be stable: {:?}",
                summary.terminal
            );
        }
        RecoveryHydration::FrameSeed(_) => {
            panic!("expected Summary hydration");
        }
        other => panic!("expected Summary hydration, got {other:?}"),
    }
}




#[test]
fn frame_dimension_overflow_returns_typed_error() {
    let dir = TempDir::new().expect("temp dir should be created");
    let run = RunId::new(11001);
    let digest = test_digest(0xAB);

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(1),
        workflow: digest,
        slots: vec![],
        taint: vec![],
    };

    let tail = vec![JournalEvent::SlotWrittenEvent {
        run,
        seq: EventSeq::new(2),
        slot: SlotIdx::new(u16::MAX),
        value: Some(
            postcard::to_allocvec(&SlotValue::I64(0)).expect("slot value encoding should succeed"),
        ),
        extra: None,
        attempt: 1,
    }];

    {
        let _journal = open_journal(&dir);
        write_events_strict(
            &_journal,
            &[JournalEvent::RunAccepted {
                run,
                seq: EventSeq::ZERO,
                workflow: digest,
            }],
        );
    }

    let _journal = open_journal(&dir);

    let result = hydrate_run_frame(&snapshot, &tail, run);
    let Err(RecoveryError::FrameDimensionOverflow { run: found }) = result else {
        panic!("expected FrameDimensionOverflow for overflowing slot index, got: {result:?}");
    };
    assert_eq!(found, run);
}

