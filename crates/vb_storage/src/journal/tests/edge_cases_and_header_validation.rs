#[test]
fn compiled_ir_returns_none_for_unwritten_digest() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let missing = WorkflowDigest::from_bytes([0xAA; DIGEST_BYTES]);
    let result = journal.compiled_ir(missing)?;
    check_assert_eq!(result, None, "missing compiled IR should return None");
    Ok(())
}

#[test]
fn snapshot_returns_none_for_missing_run() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let result = journal.snapshot(RunId::new(99999), EventSeq::new(0))?;
    check_assert_eq!(result, None, "missing snapshot should return None");
    Ok(())
}

#[test]
fn blob_returns_none_for_unwritten_digest() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let result = journal.blob([0x99; DIGEST_BYTES])?;
    check_assert_eq!(result, None, "missing blob should return None");
    Ok(())
}

#[test]
fn compiled_ir_roundtrip_large_payload() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let ir = vec![0x42u8; 65536];
    let digest = WorkflowDigest::from_bytes(blake3::hash(&ir).into());
    let record = CompiledIrRecord {
        digest,
        ir: ir.clone(),
    };
    journal.put_compiled_ir(&record)?;
    let loaded = journal.compiled_ir(digest)?.ok_or("present")?;
    check_assert_eq!(loaded.ir, ir);
    Ok(())
}

#[test]
fn persist_strict_succeeds_without_prior_writes() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    journal.persist_strict()?;
    Ok(())
}

#[test]
fn write_and_read_single_event() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(7777);
    let digest = WorkflowDigest::from_bytes([0xDD; DIGEST_BYTES]);
    let event = JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: digest,
    };
    journal.append_strict(&event)?;
    let replayed = journal.events_for_run(run)?;
    check_assert_eq!(replayed.len(), 1, "should have exactly one event");
    check_assert_eq!(
        *replayed
            .first()
            .ok_or("replayed fixture index out of range")?,
        event,
        "replayed event should match original"
    );
    Ok(())
}

#[test]
fn write_batch_100_events_read_all_in_order() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(8888);
    let count: u64 = 100;

    let events: Vec<JournalEvent> = (0..count)
        .map(|i| {
            Ok(JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(i),
                step: StepIdx::new(u16::try_from(i % 256)?),
                attempt: 1,
            })
        })
        .collect::<Result<_, std::num::TryFromIntError>>()
        .map_err(|e| e.to_string())?;

    journal.append_strict_batch(&events)?;

    let replayed = journal.events_for_run(run)?;
    check_assert_eq!(
        replayed.len(),
        usize::try_from(count)?,
        "should have exactly 100 events"
    );

    for (i, event) in replayed.iter().enumerate() {
        check_assert_eq!(
            event.seq().get(),
            u64::try_from(i)?,
            "event at index {} should have seq {}",
            i,
            i
        );
        check_assert_eq!(event.run_id(), run, "all events should belong to same run");
        check_assert_eq!(
            *event,
            *events.get(i).ok_or("events fixture index out of range")?,
            "event at index {} should match original",
            i
        );
    }
    Ok(())
}

#[test]
fn read_from_empty_journal_returns_nothing() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;

    let events = journal.events_for_run(RunId::new(1))?;
    check_assert_eq!(events.len(), 0, "empty journal should have no events");

    let source = journal.workflow_source(WorkflowDigest::from_bytes([0; DIGEST_BYTES]))?;
    check_assert_eq!(
        source,
        None,
        "empty journal should return None for workflow source"
    );

    let ir = journal.compiled_ir(WorkflowDigest::from_bytes([0; DIGEST_BYTES]))?;
    check_assert_eq!(ir, None, "empty journal should return None for compiled IR");

    let header = journal.run_header(RunId::new(1))?;
    check_assert_eq!(
        header,
        None,
        "empty journal should return None for run header"
    );

    let snap = journal.snapshot(RunId::new(1), EventSeq::new(0))?;
    check_assert_eq!(snap, None, "empty journal should return None for snapshot");

    let blob = journal.blob([0; DIGEST_BYTES])?;
    check_assert_eq!(blob, None, "empty journal should return None for blob");

    let headers = journal.run_headers()?;
    check_assert_eq!(headers.len(), 0, "empty journal should have no run headers");
    Ok(())
}

#[test]
fn header_validation_rejects_corrupted_magic_in_stored_event() -> crate::test_assertions::TestResult
{
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(9001);
    let event = make_event(run, 0);
    journal.append_strict(&event)?;

    let key = crate::keys::run_event_key(run, EventSeq::new(0))?;
    let mut value = journal
        .events
        .get(key.as_slice())?
        .ok_or("event should exist")?
        .to_vec();

    let garbage_magic: u32 = 0xDEAD_BEEF;
    let magic_bytes = garbage_magic.to_le_bytes();
    if let Some(slice) = value.get_mut(0..4) {
        slice.copy_from_slice(&magic_bytes);
    }
    let checksum = crc32c::crc32c(
        value
            .get(..CRC_OFFSET)
            .ok_or("value fixture index out of range")?,
    );
    let crc_bytes = checksum.to_le_bytes();
    if let Some(slice) = value.get_mut(CRC_OFFSET..CRC_OFFSET.saturating_add(4)) {
        slice.copy_from_slice(&crc_bytes);
    }

    journal.events.insert(key.to_vec(), value)?;

    let result = journal.events_for_run(run);
    check_condition!(
        matches!(result, Err(JournalError::BadMagic { .. })),
        "corrupted magic in stored event must yield BadMagic, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn events_for_run_rejects_header_payload_kind_mismatch() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let journal = FjallJournal::open(temp.path(), None)?;
    let run = RunId::new(9004);
    let event = JournalEvent::AskTimedOutEvent {
        run,
        seq: EventSeq::new(0),
        step: StepIdx::new(2),
        attempt: 1,
    };
    let value = crate::codec::encode_record(
        MAGIC_JOURNAL_EVENT,
        crate::RecordKind::AskAnswered,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let key = crate::keys::run_event_key(run, EventSeq::new(0))?;
    journal.events.insert(key.to_vec(), value)?;

    match journal.events_for_run(run) {
        Err(JournalError::RecordKindPayloadMismatch {
            envelope_kind,
            payload_kind,
        }) if envelope_kind == crate::RecordKind::AskAnswered.id()
            && payload_kind == crate::RecordKind::AskTimedOut.id() =>
        {
            Ok(())
        }
        Ok(_) | Err(_) => Err(Box::new(JournalError::InvalidEvent)),
    }
}

#[test]
fn events_for_run_rejects_ask_timed_out_envelope_with_ask_answered_payload()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let journal = FjallJournal::open(temp.path(), None)?;
    let run = RunId::new(9101);
    let event = JournalEvent::AskAnsweredEvent {
        run,
        seq: EventSeq::new(0),
        step: StepIdx::new(2),
        attempt: 1,
    };
    let value = crate::codec::encode_record(
        MAGIC_JOURNAL_EVENT,
        crate::RecordKind::AskTimedOut,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let key = crate::keys::run_event_key(run, EventSeq::new(0))?;
    journal.events.insert(key.to_vec(), value)?;

    match journal.events_for_run(run) {
        Err(JournalError::RecordKindPayloadMismatch {
            envelope_kind,
            payload_kind,
        }) if envelope_kind == crate::RecordKind::AskTimedOut.id()
            && payload_kind == crate::RecordKind::AskAnswered.id() =>
        {
            Ok(())
        }
        other => {
            eprintln!(
                "events_for_run must reject AskTimedOut(29) envelope carrying AskAnswered payload, got {other:?}"
            );
            Err(Box::new(JournalError::InvalidEvent))
        }
    }
}

#[test]
fn events_for_run_rejects_ask_answered_envelope_with_ask_timed_out_payload()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let journal = FjallJournal::open(temp.path(), None)?;
    let run = RunId::new(9102);
    let event = JournalEvent::AskTimedOutEvent {
        run,
        seq: EventSeq::new(0),
        step: StepIdx::new(2),
        attempt: 1,
    };
    let value = crate::codec::encode_record(
        MAGIC_JOURNAL_EVENT,
        crate::RecordKind::AskAnswered,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let key = crate::keys::run_event_key(run, EventSeq::new(0))?;
    journal.events.insert(key.to_vec(), value)?;

    match journal.events_for_run(run) {
        Err(JournalError::RecordKindPayloadMismatch {
            envelope_kind,
            payload_kind,
        }) if envelope_kind == crate::RecordKind::AskAnswered.id()
            && payload_kind == crate::RecordKind::AskTimedOut.id() =>
        {
            Ok(())
        }
        other => {
            eprintln!(
                "events_for_run must reject AskAnswered(18) envelope carrying AskTimedOut payload, got {other:?}"
            );
            Err(Box::new(JournalError::InvalidEvent))
        }
    }
}

#[test]
fn header_validation_rejects_wrong_schema_version_in_stored_event()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(9002);
    let event = make_event(run, 0);
    journal.append_strict(&event)?;

    let key = crate::keys::run_event_key(run, EventSeq::new(0))?;
    let mut value = journal
        .events
        .get(key.as_slice())?
        .ok_or("event should exist")?
        .to_vec();

    let future_version: u16 = 99;
    let version_bytes = future_version.to_le_bytes();
    if let Some(slice) = value.get_mut(4..6) {
        slice.copy_from_slice(&version_bytes);
    }
    let checksum = crc32c::crc32c(
        value
            .get(..CRC_OFFSET)
            .ok_or("value fixture index out of range")?,
    );
    let crc_bytes = checksum.to_le_bytes();
    if let Some(slice) = value.get_mut(CRC_OFFSET..CRC_OFFSET.saturating_add(4)) {
        slice.copy_from_slice(&crc_bytes);
    }

    journal.events.insert(key.to_vec(), value)?;

    let result = journal.events_for_run(run);
    check_condition!(
        matches!(result, Err(JournalError::UnsupportedSchemaVersion { .. })),
        "wrong schema version in stored event must yield UnsupportedSchemaVersion, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn snapshot_roundtrip_preserves_all_fields() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(7777);
    let workflow = WorkflowDigest::from_bytes([0x77; DIGEST_BYTES]);
    let slots = vec![0x01_u8, 0x02, 0x03, 0x04];
    let taint = vec![0xFF_u8, 0xFE, 0xFD];
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(42),
        workflow,
        slots: slots.clone(),
        taint: taint.clone(),
    };

    journal.put_snapshot(&snapshot)?;
    let loaded = journal
        .snapshot(run, EventSeq::new(42))?
        .ok_or("snapshot should exist")?;

    check_assert_eq!(loaded.run, run, "run must match");
    check_assert_eq!(loaded.seq, EventSeq::new(42), "seq must match");
    check_assert_eq!(loaded.workflow, workflow, "workflow must match");
    check_assert_eq!(loaded.slots, slots, "slots must match byte-for-byte");
    check_assert_eq!(loaded.taint, taint, "taint must match byte-for-byte");
    Ok(())
}

#[test]
fn snapshot_roundtrip_with_empty_slots_and_taint() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(7778);
    let workflow = WorkflowDigest::from_bytes([0; DIGEST_BYTES]);
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(0),
        workflow,
        slots: vec![],
        taint: vec![],
    };

    journal.put_snapshot(&snapshot)?;
    let loaded = journal
        .snapshot(run, EventSeq::new(0))?
        .ok_or("snapshot should exist")?;

    check_assert_eq!(loaded.slots.len(), 0, "slots should be empty");
    check_assert_eq!(loaded.taint.len(), 0, "taint should be empty");
    check_assert_eq!(loaded, snapshot, "full snapshot must round-trip");
    Ok(())
}

#[test]
fn source_marker_roundtrip_preserves_content_and_digest() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let source = b"workflow:\n  name: edge_test\n  steps: []".to_vec();
    let digest = WorkflowDigest::from_bytes(blake3::hash(&source).into());
    let record = WorkflowSourceRecord {
        digest,
        source: source.clone(),
    };

    journal.put_workflow_source(&record)?;
    let loaded = journal
        .workflow_source(digest)?
        .ok_or("workflow source should exist")?;

    check_assert_eq!(
        loaded.source,
        source,
        "source bytes must round-trip exactly"
    );
    check_assert_eq!(loaded.digest, digest, "digest must round-trip exactly");
    Ok(())
}

#[test]
fn source_marker_roundtrip_with_minimal_source() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let source: Vec<u8> = vec![];
    let digest = WorkflowDigest::from_bytes(blake3::hash(&source).into());
    let record = WorkflowSourceRecord {
        digest,
        source: source.clone(),
    };

    journal.put_workflow_source(&record)?;
    let loaded = journal
        .workflow_source(digest)?
        .ok_or("workflow source should exist")?;

    check_assert_eq!(loaded.source.len(), 0, "empty source should round-trip");
    check_assert_eq!(loaded.source, source);
    Ok(())
}

#[test]
fn multiple_persist_strict_calls_succeed() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(9900);
    let event = make_event(run, 0);
    journal.append_strict(&event)?;
    journal.persist_strict()?;
    journal.persist_strict()?;
    journal.persist_strict()?;
    let replayed = journal.events_for_run(run)?;
    check_assert_eq!(replayed.len(), 1);
    Ok(())
}

#[test]
fn fjall_fsync_boundary() -> crate::test_assertions::TestResult {
    let temp = tempfile::tempdir()?;
    let path = temp.path().to_path_buf();
    let run = RunId::new(4242);
    {
        let journal = FjallJournal::open(&path, None)?;
        let first = make_event(run, 0);
        let second = make_event(run, 1);
        journal.append_journaled(&first)?;
        journal.append_journaled(&second)?;
        let visible = journal.events_for_run(run)?;
        check_assert_eq!(
            visible.len(),
            2,
            "unfsynced appends must be visible pre-barrier"
        );
        let strict = make_event(run, 2);
        journal.append_strict(&strict)?;
        journal.persist_strict()?;
    }
    let reopened = FjallJournal::open(&path, None)?;
    let replayed = reopened.events_for_run(run)?;
    check_assert_eq!(
        replayed.len(),
        3,
        "all three events must survive the barrier plus reopen"
    );
    check_assert_eq!(
        (*replayed
            .first()
            .ok_or("replayed fixture index out of range")?)
        .seq(),
        EventSeq::new(0)
    );
    check_assert_eq!(
        (*replayed
            .get(1)
            .ok_or("replayed fixture index out of range")?)
        .seq(),
        EventSeq::new(1)
    );
    check_assert_eq!(
        (*replayed
            .get(2)
            .ok_or("replayed fixture index out of range")?)
        .seq(),
        EventSeq::new(2)
    );
    Ok(())
}

#[test]
fn interleaved_writes_to_different_runs_preserves_ordering() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run_a = RunId::new(10001);
    let run_b = RunId::new(10002);
    let digest = WorkflowDigest::from_bytes([0x11; DIGEST_BYTES]);

    let events = [
        JournalEvent::RunAccepted {
            run: run_a,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::RunAccepted {
            run: run_b,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::StepStarted {
            run: run_a,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::StepStarted {
            run: run_b,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::StepStarted {
            run: run_a,
            seq: EventSeq::new(2),
            step: StepIdx::new(1),
            attempt: 1,
        },
    ];
    journal.append_strict_batch(&events)?;

    let replayed_a = journal.events_for_run(run_a)?;
    let replayed_b = journal.events_for_run(run_b)?;

    check_assert_eq!(replayed_a.len(), 3, "run A should have 3 events");
    check_assert_eq!(replayed_b.len(), 2, "run B should have 2 events");
    check_assert_eq!(
        (*replayed_a
            .first()
            .ok_or("replayed_a fixture index out of range")?)
        .seq()
        .get(),
        0
    );
    check_assert_eq!(
        (*replayed_a
            .get(1)
            .ok_or("replayed_a fixture index out of range")?)
        .seq()
        .get(),
        1
    );
    check_assert_eq!(
        (*replayed_a
            .get(2)
            .ok_or("replayed_a fixture index out of range")?)
        .seq()
        .get(),
        2
    );
    check_assert_eq!(
        (*replayed_b
            .first()
            .ok_or("replayed_b fixture index out of range")?)
        .seq()
        .get(),
        0
    );
    check_assert_eq!(
        (*replayed_b
            .get(1)
            .ok_or("replayed_b fixture index out of range")?)
        .seq()
        .get(),
        1
    );
    Ok(())
}

#[test]
fn append_strict_batch_single_element_roundtrips() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(10100);
    let event = make_event(run, 0);
    journal.append_strict_batch(std::slice::from_ref(&event))?;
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
fn duplicate_event_after_batch_commit_is_rejected() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(10200);
    let event = make_event(run, 0);
    journal.append_strict_batch(std::slice::from_ref(&event))?;
    let result = journal.append_strict(&event);
    check_condition!(
        matches!(result, Err(JournalError::DuplicateEvent { .. })),
        "duplicate after batch should be rejected, got {:?}",
        result
    );
    Ok(())
}
