#[test]
fn trim_given_run_with_events_seq_0_to_9_and_snapshot_at_seq_5_trims_0_to_4()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(100);
    let digest = WorkflowDigest::from_bytes([0xAB; DIGEST_BYTES]);

    let events: Vec<JournalEvent> = (0..10u16)
        .map(|step| {
            let i = u64::from(step);
            if i == 0 {
                make_event(run, i)
            } else {
                make_step_started(run, i, step.saturating_sub(1))
            }
        })
        .collect();
    journal.append_strict_batch(&events)?;

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(5),
        workflow: digest,
        slots: vec![0u8],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot)?;

    let result = journal.trim_events_for_run(run, TrimPolicy::default())?;

    check_assert_eq!(result.run, run);
    check_assert_eq!(result.deleted_count, 5, "should delete events 0-4");
    check_assert_eq!(result.cutoff_seq, EventSeq::new(5));
    check_assert_eq!(result.status, TrimStatus::Trimmed);

    let remaining = journal.events_for_run(run)?;
    check_assert_eq!(remaining.len(), 4, "should preserve events 6-9");
    for event in &remaining {
        check_condition!(
            event.seq().get() >= 6,
            "event seq {} should be >= 6 (after snapshot at 5)",
            event.seq().get()
        );
    }
    Ok(())
}

#[test]
fn trim_given_run_already_trimmed_is_noop() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(200);
    let digest = WorkflowDigest::from_bytes([0xCD; DIGEST_BYTES]);

    let events: Vec<JournalEvent> = (0..6u16)
        .map(|step| {
            let i = u64::from(step);
            if i == 0 {
                make_event(run, i)
            } else {
                make_step_started(run, i, step.saturating_sub(1))
            }
        })
        .collect();
    journal.append_strict_batch(&events)?;

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(5),
        workflow: digest,
        slots: vec![0u8],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot)?;

    let result1 = journal.trim_events_for_run(run, TrimPolicy::default())?;
    check_assert_eq!(result1.deleted_count, 5);
    check_assert_eq!(result1.status, TrimStatus::Trimmed);

    let result2 = journal.trim_events_for_run(run, TrimPolicy::default())?;
    check_assert_eq!(result2.deleted_count, 0);
    check_assert_eq!(result2.status, TrimStatus::NoOp);
    Ok(())
}

#[test]
fn trim_zero_deletes_returns_noop_when_skip_noop_disabled() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(0x7B01);
    let digest = WorkflowDigest::from_bytes([0x80; DIGEST_BYTES]);
    write_header(&journal, run, digest)?;

    journal.append_journaled(&make_event(run, 0))?;

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(0),
        workflow: digest,
        slots: vec![0u8],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot)?;

    let policy = TrimPolicy {
        skip_noop_runs: false,
        ..TrimPolicy::default()
    };
    let result = journal.trim_events_for_run(run, policy)?;
    check_assert_eq!(
        result.deleted_count,
        0,
        "no events should be deleted when snapshot is ahead"
    );
    check_assert_eq!(
        result.status,
        TrimStatus::NoOp,
        "vb-1rqz7.27: zero-delete trim must report NoOp regardless of skip_noop_runs"
    );
    Ok(())
}

#[test]
fn trim_given_run_with_no_snapshot_returns_error() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(300);

    let events = [make_event(run, 0), make_step_started(run, 1, 0)];
    journal.append_strict_batch(&events)?;

    let result = journal.trim_events_for_run(run, TrimPolicy::default());
    check_condition!(
        matches!(result, Err(TrimError::NoDurableSnapshot { .. })),
        "should error when no durable snapshot exists, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn trim_preserves_run_header_and_snapshot() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(400);
    let digest = WorkflowDigest::from_bytes([0xEF; DIGEST_BYTES]);

    let events: Vec<JournalEvent> = (0..3u16)
        .map(|step| {
            let i = u64::from(step);
            if i == 0 {
                make_event(run, i)
            } else {
                make_step_started(run, i, step.saturating_sub(1))
            }
        })
        .collect();
    journal.append_strict_batch(&events)?;
    write_header(&journal, run, digest)?;

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow: digest,
        slots: vec![0u8],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot)?;

    journal.trim_events_for_run(run, TrimPolicy::default())?;

    let header = journal.run_header(run)?;
    let Some(header_rec) = header else {
        return Err("trim must preserve run header".into());
    };
    check_assert_eq!(
        header_rec.run,
        run,
        "preserved header must match trimmed run"
    );

    let snap = journal.snapshot(run, EventSeq::new(2))?;
    let Some(snapshot) = snap else {
        return Err("trim must preserve snapshot for trimmed run".into());
    };
    check_assert_eq!(
        snapshot.seq.get(),
        2,
        "preserved snapshot must have expected seq"
    );
    Ok(())
}

#[test]
fn trim_all_eligible_runs_skips_runs_without_snapshots() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run_a = RunId::new(500);
    let run_b = RunId::new(600);
    let digest = WorkflowDigest::from_bytes([0x11; DIGEST_BYTES]);

    let events_a = [make_event(run_a, 0), make_step_started(run_a, 1, 0)];
    journal.append_strict_batch(&events_a)?;
    write_header(&journal, run_a, digest)?;

    let events_b = [make_event(run_b, 0), make_step_started(run_b, 1, 0)];
    journal.append_strict_batch(&events_b)?;
    write_header(&journal, run_b, digest)?;

    let snapshot_a = RunSnapshot {
        run: run_a,
        seq: EventSeq::new(1),
        workflow: digest,
        slots: vec![],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot_a)?;

    let results = journal.trim_all_eligible_runs(TrimPolicy::default())?;

    check_assert_eq!(results.len(), 1, "only run A should be trimmed");
    check_assert_eq!(
        results
            .first()
            .ok_or("results fixture index out of range")?
            .run,
        run_a
    );
    check_assert_eq!(
        results
            .first()
            .ok_or("results fixture index out of range")?
            .deleted_count,
        1
    );

    let remaining_a = journal.events_for_run(run_a)?;
    check_assert_eq!(remaining_a.len(), 0);

    let remaining_b = journal.events_for_run(run_b)?;
    check_assert_eq!(remaining_b.len(), 2, "run B should be untouched");
    Ok(())
}

#[test]
fn latest_durable_snapshot_seq_returns_highest_seq() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(700);
    let digest = WorkflowDigest::from_bytes([0x22; DIGEST_BYTES]);

    let snapshots = [
        RunSnapshot {
            run,
            seq: EventSeq::new(3),
            workflow: digest,
            slots: vec![],
            taint: vec![],
        },
        RunSnapshot {
            run,
            seq: EventSeq::new(1),
            workflow: digest,
            slots: vec![],
            taint: vec![],
        },
        RunSnapshot {
            run,
            seq: EventSeq::new(5),
            workflow: digest,
            slots: vec![],
            taint: vec![],
        },
    ];

    for snap in &snapshots {
        journal.put_snapshot(snap)?;
    }

    let latest = journal.latest_durable_snapshot_seq(run)?;
    check_assert_eq!(latest, Some(EventSeq::new(5)), "latest should be seq 5");
    Ok(())
}

#[test]
fn latest_durable_snapshot_seq_returns_none_for_no_snapshots() -> crate::test_assertions::TestResult
{
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(800);

    let latest = journal.latest_durable_snapshot_seq(run)?;
    check_assert_eq!(latest, None);
    Ok(())
}
