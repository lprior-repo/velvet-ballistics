// BDD-style scenario tests for corrupt latest snapshot behavior.
// Each test uses Given/When/Then structure with exact error assertions.
// No fallback to prior snapshots is the fail-closed contract.

use crate::keys::run_snapshot_key;
use crate::codec::encode_record;
use crate::constants::MAGIC_SNAPSHOT;
use crate::constants::MAX_SNAPSHOT_BYTES;
use crate::records::RecordKind;

// =========================================================================
// Scenario 1: Corrupted snapshot magic → BadMagic, no fallback
// =========================================================================

#[test]
fn bdd_corrupt_snapshot_magic_fails_closed_no_fallback() {
    // Given a healthy journal with an earlier valid snapshot and a durable
    // latest snapshot, plus a tail
    let (_temp, journal) = temp_journal();
    let run = RunId::new(20001);
    let workflow = WorkflowDigest::from_bytes([0x01; DIGEST_BYTES]);
    let earlier_snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(1),
        workflow,
        slots: vec![0xA1, 0xB1, 0xC1],
        taint: vec![0, 0, 0],
    };
    journal.put_snapshot(&earlier_snapshot).expect("put earlier snapshot");
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow,
        slots: vec![0xA2, 0xB2, 0xC2],
        taint: vec![0, 0, 0],
    };
    journal.put_snapshot(&snapshot).expect("put snapshot");
    journal
        .append_unfsynced(&make_step_started(run, 3, 3))
        .expect("append tail event");

    // When the latest snapshot's magic is corrupted (overwrite with bad value)
    let snap_key = run_snapshot_key(run, EventSeq::new(2)).expect("key");
    let snap_value = journal
        .run_snapshot
        .get(snap_key.as_slice())
        .expect("get")
        .expect("present");
    let mut corrupt = snap_value.to_vec();
    corrupt_magic_preserving_crc(&mut corrupt);
    journal
        .run_snapshot
        .insert(snap_key.to_vec(), corrupt)
        .expect("insert corrupt");

    // Then events_for_run returns Err(BadMagic) - no fallback to prior snapshots
    let result = journal.events_for_run(run);
    assert!(
        matches!(result, Err(JournalError::BadMagic { found: 0xDEAD_BEEF })),
        "expected BadMagic with magic 0xDEAD_BEEF, got {:?}",
        result
    );
}

// =========================================================================
// Scenario 2: Corrupted payload digest → PayloadDigestMismatch, no fallback
// =========================================================================

#[test]
fn bdd_corrupt_snapshot_digest_fails_closed_no_fallback() {
    // Given a healthy journal with an earlier valid snapshot and a durable
    // latest snapshot, plus a tail
    let (_temp, journal) = temp_journal();
    let run = RunId::new(20002);
    let workflow = WorkflowDigest::from_bytes([0x02; DIGEST_BYTES]);
    let earlier_snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(1),
        workflow,
        slots: vec![0xA1, 0xB1, 0xC1],
        taint: vec![0, 0, 0],
    };
    journal.put_snapshot(&earlier_snapshot).expect("put earlier snapshot");
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow,
        slots: vec![0xA2, 0xB2, 0xC2],
        taint: vec![0, 0, 0],
    };
    journal.put_snapshot(&snapshot).expect("put snapshot");
    journal
        .append_unfsynced(&make_step_started(run, 3, 3))
        .expect("append tail event");

    // When the latest snapshot's payload is flipped (breaks digest)
    let snap_key = run_snapshot_key(run, EventSeq::new(2)).expect("key");
    let snap_value = journal
        .run_snapshot
        .get(snap_key.as_slice())
        .expect("get")
        .expect("present");
    let mut corrupt = snap_value.to_vec();
    // Flip a byte well past the header (past CRC) to hit payload only
    corrupt[snap_value.len() - 1] ^= 0xFF;
    journal
        .run_snapshot
        .insert(snap_key.to_vec(), corrupt)
        .expect("insert corrupt");

    // Then events_for_run returns Err(PayloadDigestMismatch) - no fallback
    let result = journal.events_for_run(run);
    assert!(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        "expected PayloadDigestMismatch, got {:?}",
        result
    );
}

// =========================================================================
// Scenario 3: Corrupted postcard payload → PostcardDecodeFailed, no fallback
// =========================================================================

#[test]
fn bdd_corrupt_snapshot_postcard_fails_closed_no_fallback() {
    // Given a healthy journal with an earlier valid snapshot and a durable
    // latest snapshot, plus a tail
    let (_temp, journal) = temp_journal();
    let run = RunId::new(20003);
    let workflow = WorkflowDigest::from_bytes([0x03; DIGEST_BYTES]);
    let earlier_snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(1),
        workflow,
        slots: vec![0xA1, 0xB1, 0xC1],
        taint: vec![0, 0, 0],
    };
    journal.put_snapshot(&earlier_snapshot).expect("put earlier snapshot");
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow,
        slots: vec![0xA2, 0xB2, 0xC2],
        taint: vec![0, 0, 0],
    };
    journal.put_snapshot(&snapshot).expect("put snapshot");
    journal
        .append_unfsynced(&make_step_started(run, 3, 3))
        .expect("append tail event");

    // When the latest snapshot's payload is replaced with invalid postcard bytes
    let snap_key = run_snapshot_key(run, EventSeq::new(2)).expect("key");
    // Encode an envelope with invalid payload
    let bad_value = encode_record(
        MAGIC_SNAPSHOT,
        RecordKind::Snapshot,
        2,
        &[0xFF, 0xFF, 0xFF],
        crate::constants::MAX_SNAPSHOT_BYTES,
    )
    .expect("encode bad payload");
    journal
        .run_snapshot
        .insert(snap_key.to_vec(), bad_value)
        .expect("insert corrupt");

    // Then events_for_run returns Err(PostcardDecodeFailed) - no fallback
    let result = journal.events_for_run(run);
    assert!(
        matches!(result, Err(JournalError::PostcardDecodeFailed { .. })),
        "expected PostcardDecodeFailed, got {:?}",
        result
    );
}

// =========================================================================
// Scenario 4: Wrong run ID in snapshot → WrongRun, no fallback
// =========================================================================

#[test]
fn bdd_wrong_run_in_snapshot_fails_closed_no_fallback() {
    // Given a healthy journal with an earlier valid snapshot for run A and
    // a durable latest snapshot that is actually for run B (wrong run ID)
    let (_temp, journal) = temp_journal();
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
    journal.put_snapshot(&earlier_snapshot).expect("put earlier snapshot");
    let snapshot = RunSnapshot {
        run: run_b, // snapshot belongs to run B
        seq: EventSeq::new(2),
        workflow,
        slots: vec![0xA2, 0xB2, 0xC2],
        taint: vec![0, 0, 0],
    };

    // When we write the snapshot under run A's key
    let snap_key = run_snapshot_key(run_a, EventSeq::new(2)).expect("key");
    let snap_value = encode_record(
        MAGIC_SNAPSHOT,
        RecordKind::Snapshot,
        2,
        &snapshot,
        crate::constants::MAX_SNAPSHOT_BYTES,
    )
    .expect("encode");
    journal
        .run_snapshot
        .insert(snap_key.to_vec(), snap_value)
        .expect("insert");
    journal
        .append_unfsynced(&make_step_started(run_a, 3, 3))
        .expect("append tail");

    // Then events_for_run returns Err(WrongRun) - no fallback to the earlier snapshot
    let result = journal.events_for_run(run_a);
    assert!(
        matches!(result, Err(JournalError::WrongRun { expected, actual }) if expected == run_a && actual == run_b),
        "expected WrongRun with correct fields, got {:?}",
        result
    );
}

// =========================================================================
// Scenario 5: No snapshot → replay from seq 0 (no fallback behavior)
// =========================================================================

#[test]
fn bdd_no_snapshot_replays_from_seq_zero() {
    // Given a journal with events but no snapshot
    let (_temp, journal) = temp_journal();
    let run = RunId::new(20005);
    journal
        .append_unfsynced(&make_step_started(run, 0, 0))
        .expect("append event 0");
    journal
        .append_unfsynced(&make_step_started(run, 1, 1))
        .expect("append event 1");
    journal
        .append_unfsynced(&make_step_started(run, 2, 2))
        .expect("append event 2");
    journal
        .append_unfsynced(&make_step_started(run, 3, 3))
        .expect("append event 3");

    // When events_for_run is called
    let events = journal.events_for_run(run).expect("replay from seq 0");

    // Then all events are returned from seq 0 (no snapshot fallback behavior)
    assert_eq!(events.len(), 4, "should replay all 4 events");
    assert_eq!(events[0].seq(), EventSeq::new(0));
    assert_eq!(events[1].seq(), EventSeq::new(1));
    assert_eq!(events[2].seq(), EventSeq::new(2));
    assert_eq!(events[3].seq(), EventSeq::new(3));
}

// =========================================================================
// Scenario 6: Sequence gap after snapshot → SequenceGap, snapshot doesn't mask gap
// =========================================================================

#[test]
fn bdd_tail_sequence_gap_after_snapshot_fails_closed() {
    // Given a healthy journal with a durable snapshot at seq 2
    let (_temp, journal) = temp_journal();
    let run = RunId::new(20006);
    let workflow = WorkflowDigest::from_bytes([0x06; DIGEST_BYTES]);
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow,
        slots: vec![],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot).expect("put snapshot");

    // When the tail has a sequence gap (seq 3 missing, seq 4 present)
    journal
        .append_unfsynced(&make_step_started(run, 4, 4))
        .expect("append out-of-order tail");

    // Then events_for_run returns Err(SequenceGap) - the snapshot does not
    // mask the tail gap; fail-closed requires contiguous tail after snapshot
    let result = journal.events_for_run(run);
    assert!(
        matches!(
            result,
            Err(JournalError::SequenceGap { expected, actual })
                if expected == EventSeq::new(3) && actual == EventSeq::new(4)
        ),
        "expected SequenceGap with expected=3 actual=4, got {:?}",
        result
    );
}

// =========================================================================
// Scenario 7: Snapshot slot taint preserved in recovery frame
// =========================================================================

#[test]
fn bdd_snapshot_taint_propagated_to_recovery_frame() {
    // Given a journal with a durable snapshot that has slot taints
    let (_temp, journal) = temp_journal();
    let run = RunId::new(20007);
    let workflow = WorkflowDigest::from_bytes([0x07; DIGEST_BYTES]);
    let slots = vec![0x01, 0x02, 0x03];
    // Taint mask: slot 0 tainted (0x01), slot 1 clean (0x00), slot 2 tainted (0x01)
    let taint = vec![0x01, 0x00, 0x01];
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow,
        slots: slots.clone(),
        taint: taint.clone(),
    };
    journal.put_snapshot(&snapshot).expect("put snapshot");

    // When the recovery frame is reconstructed from the snapshot
    let loaded = journal
        .snapshot(run, EventSeq::new(2))
        .expect("get snapshot")
        .expect("present");

    // Then the taint metadata is preserved exactly
    assert_eq!(loaded.slots, slots, "slots must be preserved");
    assert_eq!(loaded.taint, taint, "taint metadata must be preserved");
    assert_eq!(loaded.taint.len(), 3, "taint mask length must match slot count");
    assert_eq!(loaded.taint[0], 0x01, "slot 0 taint preserved");
    assert_eq!(loaded.taint[1], 0x00, "slot 1 clean preserved");
    assert_eq!(loaded.taint[2], 0x01, "slot 2 taint preserved");
}
