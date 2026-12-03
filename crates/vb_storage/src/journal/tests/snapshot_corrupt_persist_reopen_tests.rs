// Persist/reopen crash-simulation tests for corrupt snapshot fail-closed behavior.
// These prove that Fjall durability preserves corruption across process restarts,
// and the fail-closed behavior is observed even after the journal is reopened.

// =========================================================================
// Test 1: Corrupt snapshot survives Fjall persist/reopen and still fails closed
// =========================================================================

#[test]
fn persist_corrupt_snapshot_survives_reopen_and_fails_closed() {
    // Given a temporary journal directory
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = temp.path();

    let run = RunId::new(70001);
    let workflow = WorkflowDigest::from_bytes([0x70; 32]);

    // Open, write healthy journal with snapshot + tail, close
    {
        let journal = FjallJournal::open(dir, None).expect("open journal");
        journal
            .append_unfsynced(&crate::journal::tests::make_step_started(run, 0, 0))
            .expect("append event 0");
        journal
            .append_unfsynced(&crate::journal::tests::make_step_started(run, 1, 1))
            .expect("append event 1");

        let snapshot = crate::recovery::RunSnapshot {
            run,
            seq: EventSeq::new(2),
            workflow,
            slots: vec![],
            taint: vec![],
        };
        journal.put_snapshot(&snapshot).expect("put snapshot");
        journal
            .append_unfsynced(&crate::journal::tests::make_step_started(run, 3, 3))
            .expect("append tail");

        // Close the journal (drop handles Fjall persist)
        drop(journal);
    }

    // Reopen, inject corruption, verify fail-closed
    {
        let journal = FjallJournal::open(dir, None).expect("reopen journal");

        // Verify healthy journal replays correctly first
        let healthy_events = journal.events_for_run(run).expect("healthy replay");
        assert_eq!(healthy_events.len(), 1, "should replay only tail");
        assert_eq!(healthy_events[0].seq(), EventSeq::new(3));

        // Now inject corruption
        let snap_key = crate::keys::run_snapshot_key(run, EventSeq::new(2))
            .expect("snapshot key");
        let snap_value = journal
            .run_snapshot
            .get(snap_key.as_slice())
            .expect("get snapshot")
            .expect("snapshot present");
        let mut corrupt = snap_value.to_vec();
        corrupt_magic_preserving_crc(&mut corrupt);
        journal
            .run_snapshot
            .insert(snap_key.to_vec(), corrupt)
            .expect("insert corrupt");

        // Verify fail-closed behavior persists after reopening
        let result = journal.events_for_run(run);
        assert!(
            matches!(result, Err(JournalError::BadMagic { found: 0xDEAD_BEEF })),
            "corrupted snapshot must fail closed after reopen, got {:?}",
            result
        );

        drop(journal);
    }
}

// =========================================================================
// Test 2: Healthy journal survives persist/reopen without fail-closed
// =========================================================================

#[test]
fn persist_healthy_journal_survives_reopen_without_failing() {
    // Given a temporary journal directory
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = temp.path();

    let run = RunId::new(70002);
    let workflow = WorkflowDigest::from_bytes([0x71; 32]);

    // Open, write healthy journal, close
    {
        let journal = FjallJournal::open(dir, None).expect("open journal");
        journal
            .append_unfsynced(&crate::journal::tests::make_step_started(run, 0, 0))
            .expect("append event 0");
        journal
            .append_unfsynced(&crate::journal::tests::make_step_started(run, 1, 1))
            .expect("append event 1");

        let snapshot = crate::recovery::RunSnapshot {
            run,
            seq: EventSeq::new(2),
            workflow,
            slots: vec![1, 2, 3],
            taint: vec![0, 0, 0],
        };
        journal.put_snapshot(&snapshot).expect("put snapshot");
        journal
            .append_unfsynced(&crate::journal::tests::make_step_started(run, 3, 3))
            .expect("append tail");

        drop(journal);
    }

    // Reopen and verify replay works (no fail-closed for healthy journal)
    {
        let journal = FjallJournal::open(dir, None).expect("reopen journal");
        let events = journal.events_for_run(run).expect("replay after reopen");
        assert_eq!(events.len(), 1, "should replay only tail event");
        assert_eq!(events[0].seq(), EventSeq::new(3));

        // Also verify snapshot taint survived reopen
        let snapshot = journal
            .snapshot(run, EventSeq::new(2))
            .expect("get snapshot")
            .expect("snapshot present");
        assert_eq!(snapshot.slots, vec![1, 2, 3], "slot values must survive reopen");
        assert_eq!(snapshot.taint, vec![0, 0, 0], "taint mask must survive reopen");

        drop(journal);
    }
}
