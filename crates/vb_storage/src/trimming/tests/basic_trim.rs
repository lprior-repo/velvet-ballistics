#[test]
fn refused_destructive_trim_preserves_full_cold_recovery_after_reopen()
-> crate::test_assertions::TestResult {
    let (temp, journal) = temp_journal()?;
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

    let result = journal.trim_events_for_run(run, TrimPolicy::default());
    check_condition!(
        matches!(result, Err(TrimError::DestructiveTrimDisabled { run: actual, cutoff_seq })
        if actual == run && cutoff_seq == EventSeq::new(5))
    );
    drop(journal);

    let reopened = FjallJournal::open(&temp, None)?;
    let mut tracker = crate::recovery::ActionReplayTracker::new();
    let recovered = crate::recovery::recover_full_journal(&reopened, run, &mut tracker, &[], &[])?;
    check_assert_eq!(recovered, events);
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

    // Emulate the legacy format: only seq 5 survives, with no trim marker.
    let mut legacy_trim = journal.database.batch();
    for seq in 0..5 {
        legacy_trim.remove(
            &journal.events,
            crate::keys::run_event_key(run, EventSeq::new(seq))?,
        );
    }
    legacy_trim.commit()?;

    let result = journal.trim_events_for_run(run, TrimPolicy::default())?;
    check_assert_eq!(
        result,
        TrimmedRunResult {
            run,
            deleted_count: 0,
            cutoff_seq: snapshot.seq,
            status: TrimStatus::NoOp,
        }
    );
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
        "a snapshot at sequence zero has no prefix to delete"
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
fn refused_trim_preserves_run_header_and_snapshot() -> crate::test_assertions::TestResult {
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

    check_condition!(matches!(
        journal.trim_events_for_run(run, TrimPolicy::default()),
        Err(TrimError::DestructiveTrimDisabled { .. })
    ));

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
fn trim_diagnostic_blocks_runs_without_snapshots() -> crate::test_assertions::TestResult {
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
        seq: EventSeq::ZERO,
        workflow: digest,
        slots: vec![],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot_a)?;

    let diagnostic = journal.trim_eligibility_diagnostic(TrimPolicy::default())?;

    check_assert_eq!(
        diagnostic.runs,
        vec![
            TrimEligibility::Eligible {
                run: run_a,
                safe_point: EventSeq::ZERO,
                events_trimmable: 0,
            },
            TrimEligibility::Blocked {
                run: run_b,
                blocker: TrimBlocker::NoDurableSnapshot,
            },
        ]
    );
    check_assert_eq!(journal.events_for_run_full(run_a)?, events_a);
    check_assert_eq!(journal.events_for_run_full(run_b)?, events_b);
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
