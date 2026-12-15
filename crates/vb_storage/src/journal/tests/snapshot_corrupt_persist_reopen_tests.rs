#[test]
fn persist_corrupt_snapshot_survives_reopen_and_fails_closed() -> crate::test_assertions::TestResult
{
    let temp = tempfile::tempdir()?;
    let dir = temp.path();

    let run = RunId::new(70001);
    let workflow = WorkflowDigest::from_bytes([0x70; 32]);

    {
        let journal = FjallJournal::open(dir, None)?;
        journal.append_unfsynced(&crate::journal::tests::make_step_started(run, 0, 0))?;
        journal.append_unfsynced(&crate::journal::tests::make_step_started(run, 1, 1))?;

        let snapshot = crate::recovery::RunSnapshot {
            run,
            seq: EventSeq::new(2),
            workflow,
            slots: vec![],
            taint: vec![],
        };
        journal.put_snapshot(&snapshot)?;
        journal.append_unfsynced(&crate::journal::tests::make_step_started(run, 3, 3))?;

        drop(journal);
    }

    {
        let journal = FjallJournal::open(dir, None)?;

        let healthy_events = journal.events_for_run(run)?;
        check_assert_eq!(healthy_events.len(), 1, "should replay only tail");
        check_assert_eq!(
            (*healthy_events
                .first()
                .ok_or("healthy_events fixture index out of range")?)
            .seq(),
            EventSeq::new(3)
        );

        let snap_key = crate::keys::run_snapshot_key(run, EventSeq::new(2))?;
        let snap_value = journal
            .run_snapshot
            .get(snap_key.as_slice())?
            .ok_or("snapshot present")?;
        let mut corrupt = snap_value.to_vec();
        corrupt_magic_preserving_crc(&mut corrupt)?;
        journal.run_snapshot.insert(snap_key.to_vec(), corrupt)?;

        let result = journal.events_for_run(run);
        check_condition!(
            matches!(result, Err(JournalError::BadMagic { found: 0xDEAD_BEEF })),
            "corrupted snapshot must fail closed after reopen, got {:?}",
            result
        );

        drop(journal);
    }
    Ok(())
}

#[test]
fn persist_healthy_journal_survives_reopen_without_failing() -> crate::test_assertions::TestResult {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();

    let run = RunId::new(70002);
    let workflow = WorkflowDigest::from_bytes([0x71; 32]);

    {
        let journal = FjallJournal::open(dir, None)?;
        journal.append_unfsynced(&crate::journal::tests::make_step_started(run, 0, 0))?;
        journal.append_unfsynced(&crate::journal::tests::make_step_started(run, 1, 1))?;

        let snapshot = crate::recovery::RunSnapshot {
            run,
            seq: EventSeq::new(2),
            workflow,
            slots: vec![1, 2, 3],
            taint: vec![0, 0, 0],
        };
        journal.put_snapshot(&snapshot)?;
        journal.append_unfsynced(&crate::journal::tests::make_step_started(run, 3, 3))?;

        drop(journal);
    }

    {
        let journal = FjallJournal::open(dir, None)?;
        let events = journal.events_for_run(run)?;
        check_assert_eq!(events.len(), 1, "should replay only tail event");
        check_assert_eq!(
            (*events.first().ok_or("events fixture index out of range")?).seq(),
            EventSeq::new(3)
        );

        let snapshot = journal
            .snapshot(run, EventSeq::new(2))?
            .ok_or("snapshot present")?;
        check_assert_eq!(
            snapshot.slots,
            vec![1, 2, 3],
            "slot values must survive reopen"
        );
        check_assert_eq!(
            snapshot.taint,
            vec![0, 0, 0],
            "taint mask must survive reopen"
        );

        drop(journal);
    }
    Ok(())
}
