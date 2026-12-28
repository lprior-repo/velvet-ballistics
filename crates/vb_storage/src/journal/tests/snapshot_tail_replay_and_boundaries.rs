#[test]
fn events_for_run_starts_after_snapshot_when_pre_snapshot_trimmed()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(10300);
    let workflow = WorkflowDigest::from_bytes([0x33; DIGEST_BYTES]);

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow,
        slots: vec![],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot)?;

    for seq in 3u64..6 {
        let event = JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(seq),
            step: StepIdx::new(u16::try_from(seq)?),
            attempt: 1,
        };
        journal.append_unfsynced(&event)?;
    }

    let replayed = journal.events_for_run(run)?;
    check_assert_eq!(
        replayed.len(),
        3,
        "should replay 3 events starting after snapshot seq"
    );
    check_assert_eq!(
        (*replayed
            .first()
            .ok_or("replayed fixture index out of range")?)
        .seq()
        .get(),
        3
    );
    check_assert_eq!(
        (*replayed
            .get(1)
            .ok_or("replayed fixture index out of range")?)
        .seq()
        .get(),
        4
    );
    check_assert_eq!(
        (*replayed
            .get(2)
            .ok_or("replayed fixture index out of range")?)
        .seq()
        .get(),
        5
    );
    Ok(())
}

#[test]
fn events_for_run_bounded_rejects_over_limit() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(10301);
    for seq in 0u16..2 {
        journal
            .append_unfsynced(&make_step_started(run, u64::from(seq), seq))
            .map_err(|err| err.to_string())?;
    }

    let Some(limit) = EventReplayLimit::new(1) else {
        return Err("non-zero replay limit was rejected".into());
    };
    let result = journal.events_for_run_bounded(run, limit);
    check_condition!(
        matches!(
            result,
            Err(JournalError::TooManyEvents {
                run: found_run,
                limit: 1,
                observed: 2,
            }) if found_run == run
        ),
        "bounded replay must fail closed when more events are present"
    );
    Ok(())
}

#[test]
fn events_for_run_detects_missing_first_tail_event_after_snapshot()
-> crate::test_assertions::TestResult {
    let (directory, journal) = temp_journal()?;
    let run = RunId::new(10302);
    let workflow = WorkflowDigest::from_bytes([0x44; DIGEST_BYTES]);
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow,
        slots: vec![],
        taint: vec![],
    };
    journal
        .put_snapshot(&snapshot)
        .map_err(|err| err.to_string())?;
    journal
        .insert_event_unchecked(&make_step_started(run, 4, 4))
        .map_err(|err| err.to_string())?;
    drop(journal);
    let journal = FjallJournal::open(directory.path(), None)?;
    let result = journal.events_for_run(run);
    check_condition!(
        matches!(
            result,
            Err(JournalError::SequenceGap {
                expected,
                actual,
            }) if expected == EventSeq::new(3) && actual == EventSeq::new(4)
        ),
        "missing first event after the durable snapshot must not be laundered"
    );
    journal.append_strict(&make_step_started(run, 3, 3))?;
    check_assert_eq!(
        journal.events_for_run(run)?,
        vec![make_step_started(run, 3, 3), make_step_started(run, 4, 4)]
    );
    Ok(())
}

#[test]
fn events_for_run_without_snapshot_rejects_missing_initial_sequence()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(10303);
    journal
        .insert_event_unchecked(&make_step_started(run, 4, 4))
        .map_err(|err| err.to_string())?;

    let result = journal.events_for_run(run);
    check_condition!(
        matches!(
            result,
            Err(JournalError::SequenceGap { expected, actual })
                if expected == EventSeq::new(0) && actual == EventSeq::new(4)
        ),
        "runs without snapshots must start at seq 0, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn events_for_run_rejects_corrupt_latest_snapshot_before_skipping_events()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(10304);
    let workflow = WorkflowDigest::from_bytes([0x45; DIGEST_BYTES]);
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow,
        slots: vec![],
        taint: vec![],
    };
    journal
        .put_snapshot(&snapshot)
        .map_err(|err| err.to_string())?;
    journal
        .append_unfsynced(&make_step_started(run, 3, 3))
        .map_err(|err| err.to_string())?;

    let key =
        crate::keys::run_snapshot_key(run, EventSeq::new(2)).map_err(|err| err.to_string())?;
    let mut value = journal
        .run_snapshot
        .get(key.as_slice())
        .map_err(|err| err.to_string())?
        .ok_or_else(|| "snapshot record should exist".to_owned())?
        .to_vec();
    corrupt_magic_preserving_crc(&mut value)?;
    journal
        .run_snapshot
        .insert(key.to_vec(), value)
        .map_err(|err| err.to_string())?;

    let result = journal.events_for_run(run);
    check_condition!(
        matches!(result, Err(JournalError::BadMagic { .. })),
        "corrupt latest snapshot must fail before tail replay, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn events_for_run_rejects_latest_snapshot_payload_digest_mismatch_before_tail_replay()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(10306);
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow: WorkflowDigest::from_bytes([0x47; DIGEST_BYTES]),
        slots: vec![],
        taint: vec![],
    };
    journal
        .put_snapshot(&snapshot)
        .map_err(|err| err.to_string())?;
    journal
        .append_unfsynced(&make_step_started(run, 3, 3))
        .map_err(|err| err.to_string())?;

    let key =
        crate::keys::run_snapshot_key(run, EventSeq::new(2)).map_err(|err| err.to_string())?;
    let mut value = journal
        .run_snapshot
        .get(key.as_slice())
        .map_err(|err| err.to_string())?
        .ok_or_else(|| "snapshot record should exist".to_owned())?
        .to_vec();
    let last = value
        .last_mut()
        .ok_or_else(|| "snapshot record must be non-empty".to_owned())?;
    *last ^= 0x01;
    journal
        .run_snapshot
        .insert(key.to_vec(), value)
        .map_err(|err| err.to_string())?;

    let result = journal.events_for_run(run);
    check_condition!(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        "corrupt latest snapshot payload digest must fail before tail replay, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn events_for_run_rejects_latest_snapshot_postcard_decode_failure_before_tail_replay()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(10307);
    journal
        .insert_event_unchecked(&make_step_started(run, 3, 3))
        .map_err(|err| err.to_string())?;

    let key =
        crate::keys::run_snapshot_key(run, EventSeq::new(2)).map_err(|err| err.to_string())?;
    let invalid_payload = vec![0xFF_u8];
    let value = crate::codec::encode_record(
        MAGIC_SNAPSHOT,
        crate::records::RecordKind::Snapshot,
        2,
        &invalid_payload,
        MAX_SNAPSHOT_BYTES,
    )
    .map_err(|err| err.to_string())?;
    journal
        .run_snapshot
        .insert(key.to_vec(), value)
        .map_err(|err| err.to_string())?;

    let result = journal.events_for_run(run);
    check_condition!(
        matches!(result, Err(JournalError::PostcardDecodeFailed(_))),
        "invalid latest snapshot payload must fail before tail replay, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn events_for_run_skips_corrupt_pre_snapshot_event_by_key_range()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(10305);
    for seq in 0_u64..3 {
        journal
            .append_unfsynced(&make_step_started(run, seq, u16::try_from(seq)?))
            .map_err(|err| err.to_string())?;
    }
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(1),
        workflow: WorkflowDigest::from_bytes([0x46; DIGEST_BYTES]),
        slots: vec![],
        taint: vec![],
    };
    journal
        .put_snapshot(&snapshot)
        .map_err(|err| err.to_string())?;

    let key = crate::keys::run_event_key(run, EventSeq::new(0)).map_err(|err| err.to_string())?;
    let mut value = journal
        .events
        .get(key.as_slice())
        .map_err(|err| err.to_string())?
        .ok_or_else(|| "event record should exist".to_owned())?
        .to_vec();
    corrupt_magic_preserving_crc(&mut value)?;
    journal
        .events
        .insert(key.to_vec(), value)
        .map_err(|err| err.to_string())?;

    let replayed = journal.events_for_run(run).map_err(|err| err.to_string())?;
    check_assert_eq!(replayed, vec![make_step_started(run, 2, 2)]);
    Ok(())
}

#[test]
fn compiled_ir_stores_multiple_distinct_digests() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let ir_v1 = b"compiled-v1".to_vec();
    let digest_v1 = WorkflowDigest::from_bytes(blake3::hash(&ir_v1).into());
    let record_v1 = CompiledIrRecord {
        digest: digest_v1,
        ir: ir_v1.clone(),
    };
    journal.put_compiled_ir(&record_v1)?;

    let ir_v2 = b"compiled-v2".to_vec();
    let digest_v2 = WorkflowDigest::from_bytes(blake3::hash(&ir_v2).into());
    let record_v2 = CompiledIrRecord {
        digest: digest_v2,
        ir: ir_v2.clone(),
    };
    journal.put_compiled_ir(&record_v2)?;

    let loaded_v1 = journal.compiled_ir(digest_v1)?.ok_or("present")?;
    let loaded_v2 = journal.compiled_ir(digest_v2)?.ok_or("present")?;
    check_assert_eq!(loaded_v1.ir, ir_v1);
    check_assert_eq!(loaded_v2.ir, ir_v2);
    Ok(())
}

#[test]
fn many_runs_one_event_each_are_isolated() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let count: u64 = 20;
    for i in 0u64..count {
        let run = RunId::new(11000_u64.saturating_add(i));
        let event = make_event(run, 0);
        journal.append_unfsynced(&event)?;
    }

    for i in 0u64..count {
        let run = RunId::new(11000_u64.saturating_add(i));
        let replayed = journal.events_for_run(run)?;
        check_assert_eq!(replayed.len(), 1, "run {} should have 1 event", i);
        check_assert_eq!(
            (*replayed
                .first()
                .ok_or("replayed fixture index out of range")?)
            .run_id(),
            run
        );
    }
    Ok(())
}

#[test]
fn large_batch_500_events_roundtrips() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(12000);
    let count: u64 = 500;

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
    check_assert_eq!(replayed.len(), usize::try_from(count)?);
    for (i, event) in replayed.iter().enumerate() {
        check_assert_eq!(event.seq().get(), u64::try_from(i)?);
    }
    Ok(())
}

#[test]
fn boundary_sequence_numbers_roundtrip() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(13000);
    let digest = WorkflowDigest::from_bytes([0x44; DIGEST_BYTES]);

    let e0 = JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: digest,
    };
    journal.append_unfsynced(&e0)?;

    let e1 = JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(1),
        step: StepIdx::new(0),
        attempt: 1,
    };
    journal.append_unfsynced(&e1)?;

    let replayed = journal.events_for_run(run)?;
    check_assert_eq!(replayed.len(), 2);
    check_assert_eq!(
        (*replayed
            .first()
            .ok_or("replayed fixture index out of range")?)
        .seq()
        .get(),
        0
    );
    check_assert_eq!(
        (*replayed
            .get(1)
            .ok_or("replayed fixture index out of range")?)
        .seq()
        .get(),
        1
    );
    Ok(())
}

#[test]
fn blob_large_payload_roundtrips() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let payload = vec![0xFE_u8; 16384];
    let digest: [u8; DIGEST_BYTES] = blake3::hash(&payload).into();
    let record = BlobRecord {
        digest,
        bytes: payload.clone(),
    };
    journal.put_blob(&record)?;
    let loaded = journal.blob(digest)?.ok_or("present")?;
    check_assert_eq!(loaded.bytes, payload);
    Ok(())
}

#[test]
fn batch_append_event_rejects_intra_batch_duplicate() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(14000);
    let event = make_event(run, 0);

    let mut batch = journal.batch();
    batch.append_event(&event)?;

    let second = batch.append_event(&event);
    check_condition!(
        matches!(second, Err(JournalError::DuplicateStagedKey { .. })),
        "second same-batch append must reject with DuplicateStagedKey, got {:?}",
        second
    );

    check_assert_eq!(
        batch.len(),
        1,
        "rejected append must not stage a second event"
    );
    batch.commit()?;

    let replayed = journal.events_for_run(run)?;
    check_assert_eq!(
        replayed.len(),
        1,
        "duplicate must be rejected, leaving a single durable event"
    );
    Ok(())
}

#[test]
fn batch_with_snapshot_and_event_for_same_run() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(15000);
    let workflow = WorkflowDigest::from_bytes([0x55; DIGEST_BYTES]);
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(0),
        workflow,
        slots: vec![1, 2, 3],
        taint: vec![],
    };
    let event = make_event(run, 1);

    let mut batch = journal.batch();
    batch.put_snapshot(&snapshot)?;
    batch.append_event(&event)?;
    batch.commit()?;

    let loaded_snap = journal.snapshot(run, EventSeq::new(0))?.ok_or("present")?;
    check_assert_eq!(loaded_snap.slots, vec![1, 2, 3]);
    let replayed = journal.events_for_run(run)?;
    check_assert_eq!(replayed.len(), 1);
    Ok(())
}

#[test]
fn workflow_source_near_max_bytes_is_accepted() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let source = vec![0x42u8; 131072];
    let digest = WorkflowDigest::from_bytes(blake3::hash(&source).into());
    let record = WorkflowSourceRecord {
        digest,
        source: source.clone(),
    };
    journal.put_workflow_source(&record)?;
    let loaded = journal.workflow_source(digest)?.ok_or("present")?;
    check_assert_eq!(loaded.source.len(), source.len());
    Ok(())
}

#[test]
fn run_header_with_max_field_values() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(u64::MAX);
    let digest = WorkflowDigest::from_bytes([0xFF; DIGEST_BYTES]);
    let record = RunHeaderRecord {
        run,
        workflow_id: vb_core::WorkflowId::new(u32::MAX),
        compiled_digest: digest,
        status: u8::MAX,
        accepted_at_ms: u64::MAX,
    };
    journal.put_run_header(&record)?;
    let loaded = journal.run_header(run)?.ok_or("present")?;
    check_assert_eq!(loaded.run, run);
    check_assert_eq!(loaded.workflow_id, vb_core::WorkflowId::new(u32::MAX));
    check_assert_eq!(loaded.status, u8::MAX);
    check_assert_eq!(loaded.accepted_at_ms, u64::MAX);
    Ok(())
}

#[test]
fn run_headers_empty_journal_returns_empty_vec() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let headers = journal.run_headers()?;
    check_assert_eq!(headers.len(), 0, "empty journal should have no headers");
    Ok(())
}

#[test]
fn events_for_run_wrong_run_in_snapshot() -> crate::test_assertions::TestResult {
    use crate::codec::encode_record;
    use crate::constants::{MAGIC_SNAPSHOT, MAX_SNAPSHOT_BYTES};
    use crate::records::RecordKind;

    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(10310);
    let other_run = RunId::new(99999);
    let workflow = WorkflowDigest::from_bytes([0x88; DIGEST_BYTES]);
    let snapshot = RunSnapshot {
        run: other_run,
        seq: EventSeq::new(2),
        workflow,
        slots: vec![],
        taint: vec![],
    };

    let key =
        crate::keys::run_snapshot_key(run, EventSeq::new(2)).map_err(|err| err.to_string())?;
    let value = encode_record(
        MAGIC_SNAPSHOT,
        RecordKind::Snapshot,
        2,
        &snapshot,
        MAX_SNAPSHOT_BYTES,
    )
    .map_err(|err| err.to_string())?;
    journal
        .run_snapshot
        .insert(key.to_vec(), value)
        .map_err(|err| err.to_string())?;

    journal
        .append_unfsynced(&make_step_started(run, 3, 3))
        .map_err(|err| err.to_string())?;

    let result = journal.events_for_run(run);
    check_condition!(
        matches!(result, Err(JournalError::WrongRun { .. })),
        "snapshot belonging to different run must fail with WrongRun, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn events_for_run_rejects_overwritten_snapshot_value() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(10311);
    let workflow = WorkflowDigest::from_bytes([0x99; DIGEST_BYTES]);
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow,
        slots: vec![],
        taint: vec![],
    };
    journal
        .put_snapshot(&snapshot)
        .map_err(|err| err.to_string())?;
    journal
        .append_unfsynced(&make_step_started(run, 3, 3))
        .map_err(|err| err.to_string())?;

    let snap_key =
        crate::keys::run_snapshot_key(run, EventSeq::new(2)).map_err(|err| err.to_string())?;
    let mut bad_record = vec![0u8; 32];
    bad_record
        .get_mut(..4)
        .ok_or("missing record magic")?
        .copy_from_slice(&MAGIC_SNAPSHOT.to_be_bytes());
    *bad_record.get_mut(4).ok_or("missing record kind")? =
        crate::RecordKind::Snapshot.id().to_le_bytes()[0];
    journal
        .run_snapshot
        .insert(snap_key.to_vec(), bad_record)
        .map_err(|err| err.to_string())?;

    let result = journal.events_for_run(run);
    check_condition!(
        result.is_err(),
        "overwritten corrupt snapshot value must fail closed, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn events_for_run_snapshot_envelope_sequence_mismatch() -> crate::test_assertions::TestResult {
    use crate::codec::encode_record;
    use crate::constants::{MAGIC_SNAPSHOT, MAX_SNAPSHOT_BYTES};
    use crate::records::RecordKind;

    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(10312);
    let workflow = WorkflowDigest::from_bytes([0xAA; DIGEST_BYTES]);

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow,
        slots: vec![],
        taint: vec![],
    };

    let key =
        crate::keys::run_snapshot_key(run, EventSeq::new(2)).map_err(|err| err.to_string())?;
    let value = encode_record(
        MAGIC_SNAPSHOT,
        RecordKind::Snapshot,
        1,
        &snapshot,
        MAX_SNAPSHOT_BYTES,
    )
    .map_err(|err| err.to_string())?;
    journal
        .run_snapshot
        .insert(key.to_vec(), value)
        .map_err(|err| err.to_string())?;

    let result = journal.events_for_run(run);
    check_condition!(
        matches!(
            result,
            Err(JournalError::ReplayEnvelopeSequenceMismatch { .. })
        ),
        "snapshot envelope sequence mismatch must fail with ReplayEnvelopeSequenceMismatch, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn snapshot_with_populated_slots_empty_taint() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(16000);
    let workflow = WorkflowDigest::from_bytes([0x66; DIGEST_BYTES]);
    let slots = vec![0x01_u8; 256];
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(10),
        workflow,
        slots: slots.clone(),
        taint: vec![],
    };
    journal.put_snapshot(&snapshot)?;
    let loaded = journal.snapshot(run, EventSeq::new(10))?.ok_or("present")?;
    check_assert_eq!(loaded.slots, slots);
    check_condition!(loaded.taint.is_empty());
    Ok(())
}

#[test]
fn snapshot_with_empty_slots_populated_taint() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(16001);
    let workflow = WorkflowDigest::from_bytes([0x77; DIGEST_BYTES]);
    let taint = vec![0xFF_u8; 128];
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(5),
        workflow,
        slots: vec![],
        taint: taint.clone(),
    };
    journal.put_snapshot(&snapshot)?;
    let loaded = journal.snapshot(run, EventSeq::new(5))?.ok_or("present")?;
    check_condition!(loaded.slots.is_empty());
    check_assert_eq!(loaded.taint, taint);
    Ok(())
}
