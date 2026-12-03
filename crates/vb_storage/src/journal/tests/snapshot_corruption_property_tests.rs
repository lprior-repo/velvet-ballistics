// Property tests for corrupt latest snapshot fail-closed behavior.
// No fallback to prior snapshots is the invariant under all corruption classes.

use proptest::prelude::*;

fn make_run_id(i: u64) -> RunId {
    RunId::new(i)
}

fn make_digest(bytes: u8) -> WorkflowDigest {
    WorkflowDigest::from_bytes([bytes; 32])
}

// =========================================================================
// Property 1: Random corruption of snapshot value fails closed (no fallback)
// =========================================================================

proptest! {
    #[test]
    fn ppi_010_snapshot_corruption_always_fails_closed(
        run_val in 10000u64..20000u64,
        snap_seq in 1u64..50u64,
        tail_count in 0usize..5usize,
        corrupt_byte in 0u8..255u8,
        corrupt_offset in 0usize..300usize,
    ) {
        // Given a healthy journal with snapshot and tail
        let (_temp, journal) = crate::journal::tests::temp_journal();
        let run = make_run_id(run_val);
        let workflow = make_digest(0x0A);

        // Write events up to snapshot seq
        for s in 0..snap_seq {
            journal
                .append_unfsynced(&crate::journal::tests::make_step_started(run, s, s as u16))
                .expect("append pre-snapshot");
        }

        // Put snapshot
        let snapshot = RunSnapshot {
            run,
            seq: EventSeq::new(snap_seq),
            workflow,
            slots: vec![],
            taint: vec![],
        };
        journal.put_snapshot(&snapshot).expect("put snapshot");

        // Write tail events
        for t in 0..tail_count {
            let seq = snap_seq + 1 + t as u64;
            journal
                .append_unfsynced(&crate::journal::tests::make_step_started(run, seq, seq as u16))
                .expect("append tail");
        }

        // When the snapshot value is corrupted at a random offset
        let snap_key = crate::keys::run_snapshot_key(run, EventSeq::new(snap_seq))
            .expect("snapshot key");
        let snap_value = journal
            .run_snapshot
            .get(snap_key.as_slice())
            .expect("get snapshot")
            .expect("snapshot present");
        let mut corrupt = snap_value.to_vec();

        // Change one byte in the encoded value; never allow a no-op mutation.
        let offset = corrupt_offset % corrupt.len();
        corrupt[offset] = if corrupt[offset] == corrupt_byte {
            corrupt_byte ^ 1
        } else {
            corrupt_byte
        };

        journal
            .run_snapshot
            .insert(snap_key.to_vec(), corrupt)
            .expect("insert corrupt");

        // Then events_for_run returns an error (fail-closed, no fallback)
        let result = journal.events_for_run(run);
        prop_assert!(
            result.is_err(),
            "corrupted snapshot must fail closed, not fall back to replay"
        );
    }
}

// =========================================================================
// Property 2: Snapshot slot taint is always preserved exactly
// =========================================================================

proptest! {
    #[test]
    fn ppi_011_snapshot_slot_taint_preserved(
        run_val in 30000u64..40000u64,
        slot_count in 0usize..10usize,
        slot_value in 0u8..255u8,
    ) {
        // Given a snapshot with random slot values and taint masks
        let (_temp, journal) = crate::journal::tests::temp_journal();
        let run = make_run_id(run_val);
        let workflow = make_digest(0x0B);

        let slots: Vec<u8> = (0..slot_count).map(|_| slot_value).collect();
        // Taint mask: every other slot is tainted
        let taint: Vec<u8> = (0..slot_count).map(|i| {
            if i % 2 == 0 { 0x01 } else { 0x00 }
        }).collect();

        let snapshot = RunSnapshot {
            run,
            seq: EventSeq::new(0),
            workflow,
            slots: slots.clone(),
            taint: taint.clone(),
        };
        journal.put_snapshot(&snapshot).expect("put snapshot");

        // When the snapshot is read back
        let loaded = journal
            .snapshot(run, EventSeq::new(0))
            .expect("get snapshot")
            .expect("snapshot present");

        // Then slot values and taint masks are preserved exactly
        prop_assert_eq!(loaded.slots, slots, "slots must be preserved");
        prop_assert_eq!(loaded.taint, taint, "taint mask must be preserved");
    }
}

// =========================================================================
// Property 3: Varying tail event counts after snapshot all fail closed on corruption
// =========================================================================

proptest! {
    #[test]
    fn ppi_012_corrupt_snapshot_fails_closed_any_tail_count(
        run_val in 50000u64..60000u64,
        tail_count in 0usize..20usize,
    ) {
        // Given a healthy journal with snapshot and arbitrary tail count
        let (_temp, journal) = crate::journal::tests::temp_journal();
        let run = make_run_id(run_val);
        let workflow = make_digest(0x0C);

        let snapshot = RunSnapshot {
            run,
            seq: EventSeq::new(2),
            workflow,
            slots: vec![],
            taint: vec![],
        };
        journal.put_snapshot(&snapshot).expect("put snapshot");

        // Write tail events
        for t in 0..tail_count {
            let seq = 3 + t as u64;
            journal
                .append_unfsynced(&crate::journal::tests::make_step_started(run, seq, seq as u16))
                .expect("append tail");
        }

        // When the snapshot magic is corrupted
        let snap_key = crate::keys::run_snapshot_key(run, EventSeq::new(2))
            .expect("snapshot key");
        let snap_value = journal
            .run_snapshot
            .get(snap_key.as_slice())
            .expect("get snapshot")
            .expect("snapshot present");
        let mut corrupt = snap_value.to_vec();
        corrupt[0] = 0; // corrupt first magic byte
        journal
            .run_snapshot
            .insert(snap_key.to_vec(), corrupt)
            .expect("insert corrupt");

        // Then events_for_run returns an error regardless of tail count
        let result = journal.events_for_run(run);
        prop_assert!(
            result.is_err(),
            "corrupted snapshot must fail closed for any tail count"
        );
    }
}
