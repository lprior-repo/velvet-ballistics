use crate::codec::encode_record;
use crate::constants::MAGIC_SNAPSHOT;
use crate::constants::MAX_SNAPSHOT_BYTES;
use crate::keys::run_snapshot_key;
use crate::records::RecordKind;

#[test]
fn bdd_corrupt_snapshot_magic_fails_closed_no_fallback() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(20001);
    let workflow = WorkflowDigest::from_bytes([0x01; DIGEST_BYTES]);
    let earlier_snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(1),
        workflow,
        slots: vec![0xA1, 0xB1, 0xC1],
        taint: vec![0, 0, 0],
    };
    journal.put_snapshot(&earlier_snapshot)?;
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow,
        slots: vec![0xA2, 0xB2, 0xC2],
        taint: vec![0, 0, 0],
    };
    journal.put_snapshot(&snapshot)?;
    journal.append_unfsynced(&make_step_started(run, 3, 3))?;

    let snap_key = run_snapshot_key(run, EventSeq::new(2))?;
    let snap_value = journal
        .run_snapshot
        .get(snap_key.as_slice())?
        .ok_or("present")?;
    let mut corrupt = snap_value.to_vec();
    corrupt_magic_preserving_crc(&mut corrupt)?;
    journal.run_snapshot.insert(snap_key.to_vec(), corrupt)?;

    let result = journal.events_for_run(run);
    check_condition!(
        matches!(result, Err(JournalError::BadMagic { found: 0xDEAD_BEEF })),
        "expected BadMagic with magic 0xDEAD_BEEF, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn bdd_corrupt_snapshot_digest_fails_closed_no_fallback() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(20002);
    let workflow = WorkflowDigest::from_bytes([0x02; DIGEST_BYTES]);
    let earlier_snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(1),
        workflow,
        slots: vec![0xA1, 0xB1, 0xC1],
        taint: vec![0, 0, 0],
    };
    journal.put_snapshot(&earlier_snapshot)?;
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow,
        slots: vec![0xA2, 0xB2, 0xC2],
        taint: vec![0, 0, 0],
    };
    journal.put_snapshot(&snapshot)?;
    journal.append_unfsynced(&make_step_started(run, 3, 3))?;

    let snap_key = run_snapshot_key(run, EventSeq::new(2))?;
    let snap_value = journal
        .run_snapshot
        .get(snap_key.as_slice())?
        .ok_or("present")?;
    let mut corrupt = snap_value.to_vec();
    *corrupt
        .get_mut(snap_value.len() - 1)
        .ok_or("corrupt fixture index out of range")? ^= 0xFF;
    journal.run_snapshot.insert(snap_key.to_vec(), corrupt)?;

    let result = journal.events_for_run(run);
    check_condition!(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        "expected PayloadDigestMismatch, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn bdd_corrupt_snapshot_postcard_fails_closed_no_fallback() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(20003);
    let workflow = WorkflowDigest::from_bytes([0x03; DIGEST_BYTES]);
    let earlier_snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(1),
        workflow,
        slots: vec![0xA1, 0xB1, 0xC1],
        taint: vec![0, 0, 0],
    };
    journal.put_snapshot(&earlier_snapshot)?;
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow,
        slots: vec![0xA2, 0xB2, 0xC2],
        taint: vec![0, 0, 0],
    };
    journal.put_snapshot(&snapshot)?;
    journal.append_unfsynced(&make_step_started(run, 3, 3))?;

    let snap_key = run_snapshot_key(run, EventSeq::new(2))?;
    let bad_value = encode_record(
        MAGIC_SNAPSHOT,
        RecordKind::Snapshot,
        2,
        &[0xFF, 0xFF, 0xFF],
        crate::constants::MAX_SNAPSHOT_BYTES,
    )?;
    journal.run_snapshot.insert(snap_key.to_vec(), bad_value)?;

    let result = journal.events_for_run(run);
    check_condition!(
        matches!(result, Err(JournalError::PostcardDecodeFailed { .. })),
        "expected PostcardDecodeFailed, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn bdd_wrong_run_in_snapshot_fails_closed_no_fallback() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run_a = RunId::new(20004);
    let run_b = RunId::new(99999);
    let workflow = WorkflowDigest::from_bytes([0x04; DIGEST_BYTES]);
    let earlier_snapshot = RunSnapshot {
        run: run_a,
        seq: EventSeq::new(1),
        workflow,
        slots: vec![0xA1, 0xB1, 0xC1],
        taint: vec![0, 0, 0],
    };
    journal.put_snapshot(&earlier_snapshot)?;
    let snapshot = RunSnapshot {
        run: run_b,
        seq: EventSeq::new(2),
        workflow,
        slots: vec![0xA2, 0xB2, 0xC2],
        taint: vec![0, 0, 0],
    };

    let snap_key = run_snapshot_key(run_a, EventSeq::new(2))?;
    let snap_value = encode_record(
        MAGIC_SNAPSHOT,
        RecordKind::Snapshot,
        2,
        &snapshot,
        crate::constants::MAX_SNAPSHOT_BYTES,
    )?;
    journal.run_snapshot.insert(snap_key.to_vec(), snap_value)?;
    journal.append_unfsynced(&make_step_started(run_a, 3, 3))?;

    let result = journal.events_for_run(run_a);
    check_condition!(
        matches!(result, Err(JournalError::WrongRun { expected, actual }) if expected == run_a && actual == run_b),
        "expected WrongRun with correct fields, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn bdd_no_snapshot_replays_from_seq_zero() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(20005);
    journal.append_unfsynced(&make_step_started(run, 0, 0))?;
    journal.append_unfsynced(&make_step_started(run, 1, 1))?;
    journal.append_unfsynced(&make_step_started(run, 2, 2))?;
    journal.append_unfsynced(&make_step_started(run, 3, 3))?;

    let events = journal.events_for_run(run)?;

    check_assert_eq!(events.len(), 4, "should replay all 4 events");
    check_assert_eq!(
        (*events.first().ok_or("events fixture index out of range")?).seq(),
        EventSeq::new(0)
    );
    check_assert_eq!(
        (*events.get(1).ok_or("events fixture index out of range")?).seq(),
        EventSeq::new(1)
    );
    check_assert_eq!(
        (*events.get(2).ok_or("events fixture index out of range")?).seq(),
        EventSeq::new(2)
    );
    check_assert_eq!(
        (*events.get(3).ok_or("events fixture index out of range")?).seq(),
        EventSeq::new(3)
    );
    Ok(())
}

#[test]
fn bdd_tail_sequence_gap_after_snapshot_fails_closed() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(20006);
    let workflow = WorkflowDigest::from_bytes([0x06; DIGEST_BYTES]);
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow,
        slots: vec![],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot)?;

    journal.insert_event_unchecked(&make_step_started(run, 4, 4))?;

    let result = journal.events_for_run(run);
    check_condition!(
        matches!(
            result,
            Err(JournalError::SequenceGap { expected, actual })
                if expected == EventSeq::new(3) && actual == EventSeq::new(4)
        ),
        "expected SequenceGap with expected=3 actual=4, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn bdd_snapshot_taint_propagated_to_recovery_frame() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(20007);
    let workflow = WorkflowDigest::from_bytes([0x07; DIGEST_BYTES]);
    let slots = vec![0x01, 0x02, 0x03];
    let taint = vec![0x01, 0x00, 0x01];
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow,
        slots: slots.clone(),
        taint: taint.clone(),
    };
    journal.put_snapshot(&snapshot)?;

    let loaded = journal.snapshot(run, EventSeq::new(2))?.ok_or("present")?;

    check_assert_eq!(loaded.slots, slots, "slots must be preserved");
    check_assert_eq!(loaded.taint, taint, "taint metadata must be preserved");
    check_assert_eq!(
        loaded.taint.len(),
        3,
        "taint mask length must match slot count"
    );
    check_assert_eq!(
        *loaded
            .taint
            .first()
            .ok_or("loaded.taint fixture index out of range")?,
        0x01,
        "slot 0 taint preserved"
    );
    check_assert_eq!(
        *loaded
            .taint
            .get(1)
            .ok_or("loaded.taint fixture index out of range")?,
        0x00,
        "slot 1 clean preserved"
    );
    check_assert_eq!(
        *loaded
            .taint
            .get(2)
            .ok_or("loaded.taint fixture index out of range")?,
        0x01,
        "slot 2 taint preserved"
    );
    Ok(())
}
