#[test]
fn append_queued_unfsynced_then_read_back() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(17000);
    let event = make_event(run, 0);
    journal.append_queued_unfsynced(&event)?;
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
fn consecutive_append_journaled_calls() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(18000);

    for seq in 0u64..10 {
        let event = JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(seq),
            step: StepIdx::new(u16::try_from(seq)?),
            attempt: 1,
        };
        journal.append_journaled(&event)?;
    }

    let replayed = journal.events_for_run(run)?;
    check_assert_eq!(replayed.len(), 10);
    for (i, event) in replayed.iter().enumerate() {
        check_assert_eq!(event.seq().get(), u64::try_from(i)?);
    }
    Ok(())
}

#[test]
fn mixed_durability_modes_on_same_run() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(19000);
    let digest = WorkflowDigest::from_bytes([0x88; DIGEST_BYTES]);

    let e0 = JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: digest,
    };
    journal.append_strict(&e0)?;

    let e1 = JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(1),
        step: StepIdx::new(0),
        attempt: 1,
    };
    journal.append_journaled(&e1)?;

    let e2 = JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(2),
        step: StepIdx::new(1),
        attempt: 1,
    };
    journal.append_strict(&e2)?;

    let replayed = journal.events_for_run(run)?;
    check_assert_eq!(replayed.len(), 3);
    check_assert_eq!(
        *replayed
            .first()
            .ok_or("replayed fixture index out of range")?,
        e0
    );
    check_assert_eq!(
        *replayed
            .get(1)
            .ok_or("replayed fixture index out of range")?,
        e1
    );
    check_assert_eq!(
        *replayed
            .get(2)
            .ok_or("replayed fixture index out of range")?,
        e2
    );
    Ok(())
}

#[test]
fn index_keyspaces_empty_after_regular_writes() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(20000);
    let event = make_event(run, 0);
    journal.append_strict(&event)?;

    let mut status_count = 0usize;
    for item in journal.index_status.iter() {
        check_condition!(item.key().is_ok());
        status_count = status_count.saturating_add(1);
    }
    check_assert_eq!(status_count, 0, "status index should be empty");

    let mut workflow_count = 0usize;
    for item in journal.index_workflow.iter() {
        check_condition!(item.key().is_ok());
        workflow_count = workflow_count.saturating_add(1);
    }
    check_assert_eq!(workflow_count, 0, "workflow index should be empty");

    let mut action_count = 0usize;
    for item in journal.index_action.iter() {
        check_condition!(item.key().is_ok());
        action_count = action_count.saturating_add(1);
    }
    check_assert_eq!(action_count, 0, "action index should be empty");
    Ok(())
}

#[test]
fn all_declared_keyspaces_are_iterable_after_open() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    check_condition!(journal.workflow_source.iter().next().is_none());
    check_condition!(journal.compiled_ir.iter().next().is_none());
    check_condition!(journal.run_header.iter().next().is_none());
    check_condition!(journal.events.iter().next().is_none());
    check_condition!(journal.run_snapshot.iter().next().is_none());
    check_condition!(journal.run_checkpoint.iter().next().is_none());
    check_condition!(journal.blob.iter().next().is_none());
    check_condition!(journal.index_status.iter().next().is_none());
    check_condition!(journal.index_workflow.iter().next().is_none());
    check_condition!(journal.index_action.iter().next().is_none());
    Ok(())
}

#[test]
fn close_succeeds_on_clean_journal() -> crate::test_assertions::TestResult {
    let (_temp, mut journal) = temp_journal()?;
    journal.close()?;
    Ok(())
}

#[test]
fn close_returns_unit_on_success() -> crate::test_assertions::TestResult {
    let (_temp, mut journal) = temp_journal()?;
    let result = journal.close();
    check_condition!(result.is_ok(), "close should return Ok(()) on success");
    Ok(())
}

#[test]
fn drop_releases_process_lock_even_without_explicit_close() -> crate::test_assertions::TestResult {
    let temp = tempfile::tempdir()?;
    let path = temp.path().to_path_buf();

    {
        let journal = FjallJournal::open(&path, None)?;
        let run = RunId::new(9999);
        let digest = WorkflowDigest::from_bytes([0xEE; DIGEST_BYTES]);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        };
        journal.append_strict(&event)?;
    }

    let journal2 = FjallJournal::open(&path, None)?;
    let replayed = journal2.events_for_run(RunId::new(9999))?;
    check_assert_eq!(
        replayed.len(),
        1,
        "should have exactly one event after reopen"
    );
    Ok(())
}

#[test]
fn close_propagates_persist_errors() -> crate::test_assertions::TestResult {
    let (_temp, mut journal) = temp_journal()?;
    journal.fail_next_persist_for_test();

    let result = journal.close();
    check_condition!(
        matches!(result, Err(JournalError::StrictDurabilityFailed)),
        "close must propagate strict durability failures, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn append_queued_unfsynced_commits_to_memtable_and_is_visible_to_readers()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(7000);
    let event = make_event(run, 0);

    journal.append_queued_unfsynced(&event)?;

    let replayed = journal.events_for_run(run)?;
    check_assert_eq!(
        replayed.len(),
        1,
        "event must be visible to readers immediately after append_queued_unfsynced"
    );
    check_assert_eq!(
        *replayed
            .first()
            .ok_or("replayed fixture index out of range")?,
        event,
        "replayed event must equal appended event"
    );
    Ok(())
}

#[test]
fn append_unfsynced_helper_commits_event_to_memtable() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(7001);
    let event = make_event(run, 0);

    journal.append_unfsynced(&event)?;

    let replayed = journal.events_for_run(run)?;
    check_assert_eq!(
        replayed.len(),
        1,
        "event must be visible to readers immediately after append_unfsynced"
    );
    check_assert_eq!(
        *replayed
            .first()
            .ok_or("replayed fixture index out of range")?,
        event,
        "replayed event must equal appended event"
    );
    Ok(())
}

#[test]
fn append_unfsynced_helper_rejects_duplicate_key() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(7002);
    let event_a = make_event(run, 0);

    journal.append_unfsynced(&event_a)?;

    let event_b = make_step_started(run, 0, 0);
    let result = journal.append_unfsynced(&event_b);

    match result {
        Err(JournalError::DuplicateEvent { run: r, seq }) => {
            check_assert_eq!(r, run, "DuplicateEvent must carry the colliding run");
            check_assert_eq!(seq.get(), 0, "DuplicateEvent must carry the colliding seq");
        }
        Ok(()) => return Err("append_unfsynced must reject a duplicate (run, seq)".into()),
        Err(other) => {
            return Err(format!("append_unfsynced returned unexpected error: {other:?}").into());
        }
    }

    let replayed = journal.events_for_run(run)?;
    check_assert_eq!(replayed.len(), 1, "duplicate must not overwrite original");
    check_assert_eq!(
        *replayed
            .first()
            .ok_or("replayed fixture index out of range")?,
        event_a,
        "original record must remain intact"
    );
    Ok(())
}

#[test]
fn key_payload_mismatch_fails_replay() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = vb_core::RunId::new(7);
    let key_seq = EventSeq::new(42);
    let envelope_seq: u64 = 99;

    let event = JournalEvent::RunAccepted {
        run,
        seq: key_seq,
        workflow: WorkflowDigest::from_bytes([0; DIGEST_BYTES]),
    };

    let mut encoded = crate::codec::encode_record(
        MAGIC_JOURNAL_EVENT,
        crate::records::RecordKind::RunAccepted,
        envelope_seq,
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;

    let checksum = crc32c::crc32c(
        encoded
            .get(..56)
            .ok_or("encoded fixture index out of range")?,
    );
    encoded
        .get_mut(56..60)
        .ok_or("missing checksum field")?
        .copy_from_slice(&checksum.to_le_bytes());

    let key = crate::keys::run_event_key(run, key_seq)?;
    journal
        .events
        .insert(key.to_vec(), encoded)
        .map_err(JournalError::Fjall)?;

    let err = journal
        .events_for_run(run)
        .err()
        .ok_or("replay must reject envelope/payload sequence mismatch")?;
    check_condition!(
        matches!(
            err,
            JournalError::ReplayEnvelopeSequenceMismatch {
                run: actual_run,
                envelope_seq: 99,
                payload_seq: 42,
            } if actual_run == run
        ),
        "expected ReplayEnvelopeSequenceMismatch for run={run:?}, envelope_seq=99, payload_seq=42, got {:?}",
        err
    );
    Ok(())
}

#[test]
fn replay_rejects_key_payload_sequence_mismatch() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = vb_core::RunId::new(8);
    let key_seq = EventSeq::new(0);
    let payload_seq = EventSeq::new(1);

    let event = JournalEvent::RunAccepted {
        run,
        seq: payload_seq,
        workflow: WorkflowDigest::from_bytes([0; DIGEST_BYTES]),
    };
    let encoded = crate::codec::encode_record(
        MAGIC_JOURNAL_EVENT,
        crate::records::RecordKind::RunAccepted,
        payload_seq.get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;

    let key = crate::keys::run_event_key(run, key_seq)?;
    journal
        .events
        .insert(key.to_vec(), encoded)
        .map_err(JournalError::Fjall)?;

    let err = journal
        .events_for_run(run)
        .err()
        .ok_or("replay must reject key/payload sequence mismatch")?;
    check_condition!(
        matches!(
            err,
            JournalError::ReplayKeyMismatch {
                run: actual_run,
                key_seq: 0,
                payload_seq: 1,
            } if actual_run == run
        ),
        "expected ReplayKeyMismatch for key seq 0 and payload seq 1, got {err:?}"
    );
    Ok(())
}
