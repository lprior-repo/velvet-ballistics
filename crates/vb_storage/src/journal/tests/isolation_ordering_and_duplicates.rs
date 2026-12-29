#[test]
fn events_for_run_isolates_different_runs() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run_a = RunId::new(100);
    let run_b = RunId::new(200);

    let events_a = [make_event(run_a, 0), make_step_started(run_a, 1, 0)];
    journal.append_strict_batch(&events_a)?;

    let events_b = [
        make_event(run_b, 0),
        make_step_started(run_b, 1, 0),
        make_step_started(run_b, 2, 1),
    ];
    journal.append_strict_batch(&events_b)?;

    let replayed_a = journal.events_for_run(run_a)?;
    check_assert_eq!(replayed_a.len(), 2, "run A should have exactly 2 events");
    for event in &replayed_a {
        check_assert_eq!(event.run_id(), run_a, "replayed event must belong to run A");
    }

    let replayed_b = journal.events_for_run(run_b)?;
    check_assert_eq!(replayed_b.len(), 3, "run B should have exactly 3 events");
    for event in &replayed_b {
        check_assert_eq!(event.run_id(), run_b, "replayed event must belong to run B");
    }
    Ok(())
}

#[test]
fn run_headers_isolate_different_runs() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run_a = RunId::new(10);
    let run_b = RunId::new(20);
    let digest = WorkflowDigest::from_bytes([0; DIGEST_BYTES]);

    journal.put_run_header(&RunHeaderRecord {
        run: run_a,
        workflow_id: WorkflowId::new(1),
        compiled_digest: digest,
        status: 1,
        accepted_at_ms: 100,
    })?;

    journal.put_run_header(&RunHeaderRecord {
        run: run_b,
        workflow_id: WorkflowId::new(2),
        compiled_digest: digest,
        status: 2,
        accepted_at_ms: 200,
    })?;

    let header_a = journal.run_header(run_a)?.ok_or("A present")?;
    let header_b = journal.run_header(run_b)?.ok_or("B present")?;

    check_assert_eq!(header_a.workflow_id, WorkflowId::new(1));
    check_assert_eq!(header_a.status, 1);
    check_assert_eq!(header_b.workflow_id, WorkflowId::new(2));
    check_assert_eq!(header_b.status, 2);
    Ok(())
}

#[test]
fn snapshots_isolate_different_runs() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run_a = RunId::new(50);
    let run_b = RunId::new(60);
    let workflow = WorkflowDigest::from_bytes([0; DIGEST_BYTES]);

    journal.put_snapshot(&RunSnapshot {
        run: run_a,
        seq: EventSeq::new(1),
        workflow,
        slots: vec![0u8],
        taint: vec![],
    })?;

    journal.put_snapshot(&RunSnapshot {
        run: run_b,
        seq: EventSeq::new(1),
        workflow,
        slots: vec![1u8, 2u8, 3u8],
        taint: vec![0u8],
    })?;

    let snap_a = journal
        .snapshot(run_a, EventSeq::new(1))?
        .ok_or("present")?;
    let snap_b = journal
        .snapshot(run_b, EventSeq::new(1))?
        .ok_or("present")?;

    check_assert_eq!(snap_a.run, run_a);
    check_assert_eq!(snap_a.slots.len(), 1);
    check_assert_eq!(snap_b.run, run_b);
    check_assert_eq!(snap_b.slots.len(), 3);
    Ok(())
}

#[test]
fn events_for_run_returns_events_in_sequence_order() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(300);

    let events: Vec<JournalEvent> = (0..5)
        .map(|i| {
            Ok(JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(i),
                step: StepIdx::new(u16::try_from(i)?),
                attempt: 1,
            })
        })
        .collect::<Result<_, std::num::TryFromIntError>>()
        .map_err(|e| e.to_string())?;
    journal.append_strict_batch(&events)?;

    let replayed = journal.events_for_run(run)?;
    check_assert_eq!(replayed.len(), 5);
    for (i, event) in replayed.iter().enumerate() {
        check_assert_eq!(
            event.seq().get(),
            u64::try_from(i)?,
            "event at index {} should have seq {}",
            i,
            i
        );
    }
    Ok(())
}

#[test]
fn events_for_run_rejects_sequence_gap() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(400);

    let e0 = make_event(run, 0);
    let e2 = make_event(run, 2);
    journal.append_unfsynced(&e0)?;
    journal.insert_event_unchecked(&e2)?;

    let result = journal.events_for_run(run);
    check_condition!(
        matches!(result, Err(JournalError::SequenceGap { .. })),
        "sequence gap must be detected during replay, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn events_for_run_returns_empty_for_unknown_run() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let result = journal.events_for_run(RunId::new(99999))?;
    check_assert_eq!(result.len(), 0, "unknown run should have zero events");
    Ok(())
}

#[test]
fn append_strict_rejects_duplicate_event() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(500);
    let event = make_event(run, 0);

    journal.append_strict(&event)?;
    let result = journal.append_strict(&event);
    check_condition!(
        matches!(result, Err(JournalError::DuplicateEvent { .. })),
        "duplicate event must be rejected, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn append_journaled_succeeds_and_is_readable() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(600);
    let event = make_event(run, 0);

    journal.append_journaled(&event)?;
    let replayed = journal.events_for_run(run)?;
    check_assert_eq!(replayed.len(), 1);
    check_assert_eq!(
        *replayed
            .first()
            .ok_or("replayed fixture index out of range")?,
        event
    );
    Ok(())
}

#[test]
fn append_journaled_rejects_invalid_event_without_persisting() -> crate::test_assertions::TestResult
{
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(601);
    let event = JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(0),
        step: StepIdx::new(1),
        attempt: 0,
    };

    let result = journal.append_journaled(&event);

    check_condition!(
        matches!(result, Err(JournalError::InvalidEvent)),
        "invalid event must be rejected before storage, got {:?}",
        result
    );
    check_assert_eq!(journal.get_event_bytes(run, EventSeq::new(0))?, None);
    Ok(())
}

#[test]
fn append_strict_batch_rejects_invalid_event_without_partial_commit()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(602);
    let events = [
        make_event(run, 0),
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(1),
            attempt: 0,
        },
    ];

    let result = journal.append_strict_batch(&events);

    check_condition!(
        matches!(result, Err(JournalError::InvalidEvent)),
        "invalid batch event must fail closed, got {:?}",
        result
    );
    check_assert_eq!(journal.get_event_bytes(run, EventSeq::new(0))?, None);
    check_assert_eq!(journal.get_event_bytes(run, EventSeq::new(1))?, None);
    Ok(())
}

#[test]
fn append_strict_batch_writes_all_events() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(700);
    let events = [
        make_event(run, 0),
        make_step_started(run, 1, 0),
        JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(2),
            result: SlotIdx::new(0),
            attempt: 1,
        },
    ];
    journal.append_strict_batch(&events)?;
    let replayed = journal.events_for_run(run)?;
    check_assert_eq!(replayed.len(), 3);
    check_assert_eq!(
        *replayed
            .first()
            .ok_or("replayed fixture index out of range")?,
        events[0]
    );
    check_assert_eq!(
        *replayed
            .get(1)
            .ok_or("replayed fixture index out of range")?,
        events[1]
    );
    check_assert_eq!(
        *replayed
            .get(2)
            .ok_or("replayed fixture index out of range")?,
        events[2]
    );
    Ok(())
}

#[test]
fn append_strict_batch_on_empty_is_ok() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let result = journal.append_strict_batch(&[]);
    check_condition!(result.is_ok(), "empty batch should succeed");
    Ok(())
}

#[test]
fn declared_keyspaces_match_the_exact_contract_and_open() -> crate::test_assertions::TestResult {
    let declared = FjallJournal::declared_keyspaces();
    check_assert_eq!(
        declared,
        [
            "workflow_source",
            "compiled_ir",
            "run_header",
            "run_event",
            "run_snapshot",
            "run_checkpoint",
            "blob",
            "index_status",
            "index_workflow",
            "index_action",
            "run_inputs",
            "emergency_deny",
            "artifact_acceptance",
        ]
    );
    let (_temp, _journal) = temp_journal()?;
    Ok(())
}

#[test]
fn verify_content_digest_accepts_valid() {
    let content = b"some bytes";
    let hash = blake3::hash(content);
    let result = verify_content_digest(content, hash.as_bytes());
    assert!(result.is_ok(), "valid content digest should pass");
}

#[test]
fn verify_content_digest_rejects_mismatch() {
    let content = b"some bytes";
    let wrong = blake3::hash(b"other bytes");
    let result = verify_content_digest(content, wrong.as_bytes());
    assert!(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        "mismatched digest should fail"
    );
}

#[test]
fn all_event_variant_roundtrip_through_journal() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(800);
    let digest = WorkflowDigest::from_bytes([0xBB; DIGEST_BYTES]);

    let events = [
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
            action: vb_core::ActionId::new(1),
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
        JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(4),
            step: StepIdx::new(0),
            action: vb_core::ActionId::new(1),
            attempt: 1,
        },
        JournalEvent::ActionFailedEvent {
            run,
            seq: EventSeq::new(5),
            step: StepIdx::new(1),
            action: vb_core::ActionId::new(2),
            attempt: 1,
        },
        JournalEvent::WaitScheduledEvent {
            run,
            seq: EventSeq::new(6),
            step: StepIdx::new(1),
            attempt: 1,
        },
        JournalEvent::AskScheduledEvent {
            run,
            seq: EventSeq::new(7),
            step: StepIdx::new(2),
            attempt: 1,
        },
        JournalEvent::AskAnsweredEvent {
            run,
            seq: EventSeq::new(8),
            step: StepIdx::new(2),
            attempt: 1,
        },
        JournalEvent::RetryScheduledEvent {
            run,
            seq: EventSeq::new(9),
            step: StepIdx::new(1),
            attempt: 1,
        },
        JournalEvent::RunCancelled {
            run,
            seq: EventSeq::new(10),
            attempt: 1,
            reason: None,
        },
    ];

    journal.append_strict_batch(&events)?;
    let replayed = journal.events_for_run(run)?;
    check_assert_eq!(replayed.len(), events.len());
    for (i, (original, replayed_event)) in events.iter().zip(replayed.iter()).enumerate() {
        check_assert_eq!(original, replayed_event, "event at index {} mismatch", i);
    }
    Ok(())
}
