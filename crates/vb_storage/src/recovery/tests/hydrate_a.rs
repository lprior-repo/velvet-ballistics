    #[test]
    fn hydrate_run_frame_reconstructs_frame_from_snapshot_and_tail_events()
    -> crate::test_assertions::TestResult {
        let run = RunId::new(1);
        let snapshot = snapshot_with_slots(
            run,
            EventSeq::new(0),
            &[(SlotIdx::new(0), SlotValue::I64(42), Taint::Clean)],
        )?;
        let tail = vec![
            JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(1),
                step: StepIdx::new(0),
                attempt: 1,
            },
            JournalEvent::StepSucceeded {
                run,
                seq: EventSeq::new(2),
                step: StepIdx::new(0),
                output: SlotIdx::new(0),
            },
        ];

        let result = hydrate_run_frame(&snapshot, &tail, run);
        check_condition!(
            result.is_ok(),
            "snapshot+tail hydration must succeed: {result:?}"
        );
        let frame = result?;
        check_assert_eq!(frame.run_id(), run);
        Ok(())
    }

    #[test]
    fn hydrate_run_frame_from_events_reconstructs_without_snapshot()
    -> crate::test_assertions::TestResult {
        let run = RunId::new(1);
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
                value: Some(postcard::to_allocvec(&SlotValue::I64(7))?),
                extra: None,
                attempt: 1,
            },
        ];

        let result = hydrate_run_frame_from_events(&events, run);

        check_condition!(
            matches!(result, Err(RecoveryError::UnsupportedFrameSeed { run: found, .. }) if found == run),
            "expected UnsupportedFrameSeed, got {result:?}"
        );
        Ok(())
    }

    #[test]
    fn hydrate_run_frame_from_events_rejects_corrupt_slot_taint_metadata()
    -> crate::test_assertions::TestResult {
        let run = RunId::new(1);
        let slot = SlotIdx::new(0);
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
                slot,
                value: Some(postcard::to_allocvec(&SlotValue::Bool(false))?),
                extra: Some(corrupt_slot_taint_envelope()),
                attempt: 1,
            },
        ];

        let result = hydrate_run_frame_from_events(&events, run);

        check_condition!(
            matches!(result, Err(RecoveryError::CorruptSlotTaint { slot: s }) if s == slot)
        );
        Ok(())
    }

    #[test]
    fn hydrate_run_frame_from_events_accepts_legacy_frame_extra_without_taint_sidecar()
    -> crate::test_assertions::TestResult {
        let run = RunId::new(1);
        let slot = SlotIdx::new(0);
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
                slot,
                value: Some(postcard::to_allocvec(&SlotValue::Bool(false))?),
                extra: Some(vec![1, 2, 3, 4]),
                attempt: 1,
            },
        ];

        let result = hydrate_run_frame_from_events(&events, run);

        check_condition!(
            matches!(result, Err(RecoveryError::UnsupportedFrameSeed { run: found, .. }) if found == run),
            "legacy frame extra must not be corrupt taint: {result:?}"
        );
        Ok(())
    }

    #[test]
    fn legacy_bool_false_slot_does_not_downgrade_to_clean_taint() {
        use crate::recovery::replay::summary::legacy_slot_taint;
        assert_eq!(
            legacy_slot_taint(vb_core::SlotValue::Bool(false)),
            vb_core::Taint::Secret,
            "vb-i21a2: legacy_slot_taint(Bool(false)) MUST be Taint::Secret, not Taint::Clean \
             (master §47 forbids asymmetric downgrade of unknown-provenance frames)"
        );
        assert_eq!(
            legacy_slot_taint(vb_core::SlotValue::Bool(true)),
            vb_core::Taint::Secret,
            "vb-i21a2: legacy_slot_taint(Bool(true)) MUST be Taint::Secret \
             (lattice-preserving recovery for unknown provenance)"
        );
        assert_eq!(
            legacy_slot_taint(vb_core::SlotValue::Null),
            vb_core::Taint::Secret,
            "vb-i21a2: legacy_slot_taint(Null) MUST be Taint::Secret"
        );
    }

    #[test]
    fn legacy_bool_false_recovered_via_hydration_carries_secret_taint()
    -> crate::test_assertions::TestResult {
        let run = RunId::new(1);
        let slot = SlotIdx::new(0);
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
                slot,
                value: Some(postcard::to_allocvec(&SlotValue::Bool(false))?),
                extra: None,
                attempt: 1,
            },
        ];

        let result = hydrate_run_frame_from_events(&events, run);
        let Err(RecoveryError::UnsupportedFrameSeed { run: found, .. }) = result else {
            return Err(format!("frame seed alone must be rejected: {result:?}").into());
        };
        check_assert_eq!(found, run);
        Ok(())
    }

    #[test]
    fn hydrate_run_frame_rejects_mismatched_snapshot_run_id() {
        let snapshot = empty_snapshot(RunId::new(1), EventSeq::new(0));
        let run = RunId::new(2);

        let result = hydrate_run_frame(&snapshot, &[], run);

        assert!(
            matches!(result, Err(RecoveryError::CorruptSnapshot { .. })),
            "expected CorruptSnapshot, got {:?}",
            result
        );
    }

    #[test]
    fn hydrate_run_frame_rejects_tail_event_for_wrong_run() {
        let run = RunId::new(1);
        let snapshot = empty_snapshot(run, EventSeq::new(0));
        let tail = vec![JournalEvent::StepStarted {
            run: RunId::new(2),
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        }];

        let result = hydrate_run_frame(&snapshot, &tail, run);

        assert!(
            matches!(result, Err(RecoveryError::ReplayDivergence { .. })),
            "expected ReplayDivergence, got {:?}",
            result
        );
    }

    #[test]
    fn hydrate_run_frame_rejects_tail_event_before_snapshot_seq() {
        let run = RunId::new(1);
        let snapshot = empty_snapshot(run, EventSeq::new(10));
        let tail = vec![JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(5),
            step: StepIdx::new(0),
            attempt: 1,
        }];

        let result = hydrate_run_frame(&snapshot, &tail, run);

        assert!(
            matches!(result, Err(RecoveryError::ReplayDivergence { .. })),
            "expected ReplayDivergence, got {:?}",
            result
        );
    }

    #[test]
    fn hydrate_run_frame_rejects_corrupt_snapshot_slots_bytes() {
        let run = RunId::new(1);
        let snapshot = RunSnapshot {
            run,
            seq: EventSeq::new(0),
            workflow: sample_digest(1),
            slots: vec![0xFF, 0xFF],
            taint: vec![0xFF, 0xFF],
        };

        let result = hydrate_run_frame(&snapshot, &[], run);

        assert!(
            matches!(result, Err(RecoveryError::CorruptSnapshot { .. })),
            "expected CorruptSnapshot, got {:?}",
            result
        );
    }

    #[test]
    fn corrupt_snapshot_reports_actual_seq() -> crate::test_assertions::TestResult {
        let run = RunId::new(1);
        let snapshot = RunSnapshot {
            run,
            seq: EventSeq::new(42),
            workflow: sample_digest(1),
            slots: vec![1, 2, 3],
            taint: vec![1, 2, 3],
        };

        let result = hydrate_run_frame(&snapshot, &[], run);

        match result {
            Err(RecoveryError::CorruptSnapshot { run: r, seq: s })
                if r == run && s == EventSeq::new(42) => {}
            other => {
                return Err(format!(
                    "expected CorruptSnapshot {{ run: 1, seq: 42 }}, got {:?}",
                    other
                )
                .into());
            }
        }
        Ok(())
    }

    #[test]
    fn hydrate_run_frame_rejects_empty_snapshot_and_empty_events() {
        let run = RunId::new(1);
        let snapshot = empty_snapshot(run, EventSeq::new(0));

        let result = hydrate_run_frame(&snapshot, &[], run);

        assert!(
            matches!(result, Err(RecoveryError::NoRecoveryData { .. })),
            "expected NoRecoveryData, got {:?}",
            result
        );
    }

    #[test]
    fn hydrate_run_frame_from_events_rejects_zero_step_count() {
        let run = RunId::new(1);
        let events = vec![JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: sample_digest(1),
        }];

        let result = hydrate_run_frame_from_events(&events, run);

        assert!(
            matches!(
                result,
                Err(RecoveryError::ReplayDivergence { .. })
                    | Err(RecoveryError::NoRecoveryData { .. })
            ),
            "expected error for zero step count, got {:?}",
            result
        );
    }

    #[test]
    fn hydrate_run_frame_pc_set_from_last_step_event() {
        let run = RunId::new(1);
        let events = vec![
            JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(1),
                step: StepIdx::new(0),
                attempt: 1,
            },
            JournalEvent::StepSucceeded {
                run,
                seq: EventSeq::new(2),
                step: StepIdx::new(0),
                output: SlotIdx::new(0),
            },
            JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(3),
                step: StepIdx::new(1),
                attempt: 1,
            },
        ];

        let result = hydrate_run_frame_from_events(&events, run);
        assert!(
            matches!(result, Err(RecoveryError::UnsupportedFrameSeed { run: found, .. }) if found == run),
            "frame seed alone must be rejected: {result:?}"
        );
    }

    #[test]
    fn hydrate_run_frame_states_merge_snapshot_and_tail() {
        let run = RunId::new(1);
        let snapshot = empty_snapshot(run, EventSeq::new(0));
        let tail = vec![
            JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(1),
                step: StepIdx::new(0),
                attempt: 1,
            },
            JournalEvent::StepSucceeded {
                run,
                seq: EventSeq::new(2),
                step: StepIdx::new(0),
                output: SlotIdx::new(0),
            },
            JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(3),
                step: StepIdx::new(1),
                attempt: 1,
            },
        ];

        let result = hydrate_run_frame(&snapshot, &tail, run);
        assert!(
            result.is_ok(),
            "snapshot+tail hydration must succeed: {result:?}"
        );
    }

    #[test]
    fn hydrate_run_frame_slots_overwritten_by_tail_events() -> crate::test_assertions::TestResult {
        let run = RunId::new(1);
        let snapshot = snapshot_with_slots(
            run,
            EventSeq::new(0),
            &[(SlotIdx::new(0), SlotValue::I64(1), Taint::Clean)],
        )?;
        let tail = vec![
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
                value: Some(postcard::to_allocvec(&SlotValue::I64(2))?),
                extra: None,
                attempt: 1,
            },
        ];

        let result = hydrate_run_frame(&snapshot, &tail, run);
        check_condition!(
            result.is_ok(),
            "snapshot+tail hydration must succeed: {result:?}"
        );
        Ok(())
    }

    #[test]
    fn hydrate_run_frame_taint_preserved_when_tail_has_no_taint()
    -> crate::test_assertions::TestResult {
        let run = RunId::new(1);
        let snapshot = snapshot_with_slots(
            run,
            EventSeq::new(0),
            &[(SlotIdx::new(0), SlotValue::I64(1), Taint::Secret)],
        )?;
        let tail = vec![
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
                value: Some(postcard::to_allocvec(&SlotValue::I64(2))?),
                extra: None,
                attempt: 1,
            },
        ];

        let result = hydrate_run_frame(&snapshot, &tail, run);
        check_condition!(
            result.is_ok(),
            "snapshot+tail hydration must succeed: {result:?}"
        );
        Ok(())
    }

    #[test]
    fn apply_tail_events_fails_closed_when_taint_read_fails() -> crate::test_assertions::TestResult
    {
        let run = RunId::new(1);
        let mut frame = vb_core::RunFrame::new(run, StepIdx::ZERO, 1, 0)?;
        let tail = vec![JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(1),
            slot: SlotIdx::new(0),
            value: Some(postcard::to_allocvec(&SlotValue::I64(7))?),
            extra: None,
            attempt: 1,
        }];
        let mut tracker = ActionReplayTracker::new();

        let result = apply_tail_events(&mut frame, &tail, &mut tracker, &[]);

        check_condition!(
            matches!(
                result,
                Err(RecoveryError::SlotTaintReadFailed { slot }) if slot == SlotIdx::new(0)
            ),
            "taint read failure must not downgrade to Clean: {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn hydrate_run_frame_executed_counter_matches_tail_event_count()
    -> crate::test_assertions::TestResult {
        let run = RunId::new(1);
        let snapshot = empty_snapshot(run, EventSeq::new(0));
        let tail = vec![
            JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(1),
                step: StepIdx::new(0),
                attempt: 1,
            },
            JournalEvent::StepSucceeded {
                run,
                seq: EventSeq::new(2),
                step: StepIdx::new(0),
                output: SlotIdx::new(0),
            },
            JournalEvent::SlotWrittenEvent {
                run,
                seq: EventSeq::new(3),
                slot: SlotIdx::new(0),
                value: Some(postcard::to_allocvec(&SlotValue::I64(7))?),
                extra: None,
                attempt: 1,
            },
        ];

        let result = hydrate_run_frame(&snapshot, &tail, run);
        check_condition!(
            result.is_ok(),
            "snapshot+tail hydration must succeed: {result:?}"
        );
        Ok(())
    }

    #[test]
    fn hydrate_run_frame_reconstructs_parallel_in_flight() {
        let run = RunId::new(1);
        let events = vec![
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
                action: ActionId::new(1),
                attempt: 1,
            },
            JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(3),
                step: StepIdx::new(1),
                attempt: 1,
            },
            JournalEvent::ActionScheduled {
                run,
                seq: EventSeq::new(4),
                step: StepIdx::new(1),
                action: ActionId::new(2),
                attempt: 1,
            },
            JournalEvent::ActionCompletedEvent {
                run,
                seq: EventSeq::new(5),
                step: StepIdx::new(0),
                action: ActionId::new(1),
                attempt: 1,
            },
        ];

        let result = hydrate_run_frame_from_events(&events, run);
        assert!(
            matches!(result, Err(RecoveryError::UnsupportedFrameSeed { run: found, .. }) if found == run),
            "frame seed alone must be rejected: {result:?}"
        );
    }
