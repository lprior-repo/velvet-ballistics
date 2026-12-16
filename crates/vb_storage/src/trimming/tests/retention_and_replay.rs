#[test]
fn terminal_retention_blocks_recent_terminal_runs() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(1000);
    let workflow_id = WorkflowId::new(1);
    let digest = WorkflowDigest::from_bytes([0x11; DIGEST_BYTES]);

    let events: Vec<JournalEvent> = (0..4u16)
        .map(|step| {
            let i = u64::from(step);
            if i == 0 {
                make_event(run, i)
            } else if i == 3 {
                make_run_finished(run, i)
            } else {
                make_step_started(run, i, step.saturating_sub(1))
            }
        })
        .collect();
    journal.append_strict_batch(&events)?;
    write_header_with_workflow(&journal, run, workflow_id, digest, 1000)?;

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow: digest,
        slots: vec![0u8],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot)?;

    let policy = TrimPolicy {
        skip_noop_runs: true,
        retain_last_n_terminal: 5,
    };
    let result = journal.trim_events_for_run(run, policy);
    check_condition!(
        matches!(result, Err(TrimError::RetentionPolicyBlocks { .. })),
        "recent terminal run should be blocked by retention, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn older_terminal_runs_are_blocked_by_recovery_not_retention() -> crate::test_assertions::TestResult
{
    let (_temp, journal) = temp_journal()?;
    let workflow_id = WorkflowId::new(1);
    let digest = WorkflowDigest::from_bytes([0x22; DIGEST_BYTES]);

    for run_id in 1u64..=5 {
        let run = RunId::new(run_id);
        let events: Vec<JournalEvent> = (0..3u16)
            .map(|step| {
                let i = u64::from(step);
                if i == 0 {
                    make_event(run, i)
                } else if i == 2 {
                    make_run_finished(run, i)
                } else {
                    make_step_started(run, i, step.saturating_sub(1))
                }
            })
            .collect();
        journal.append_strict_batch(&events)?;
        write_header_with_workflow(&journal, run, workflow_id, digest, run_id * 100)?;
        let snapshot = RunSnapshot {
            run,
            seq: EventSeq::new(1),
            workflow: digest,
            slots: vec![0u8],
            taint: vec![],
        };
        journal.put_snapshot(&snapshot)?;
    }

    let policy = TrimPolicy {
        skip_noop_runs: true,
        retain_last_n_terminal: 3,
    };

    let oldest = RunId::new(1);
    check_condition!(matches!(journal.trim_events_for_run(oldest, policy),
        Err(TrimError::DestructiveTrimDisabled { run, cutoff_seq })
            if run == oldest && cutoff_seq == EventSeq::new(1)));
    Ok(())
}

#[test]
fn non_terminal_runs_ignore_retention_policy() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(2000);
    let workflow_id = WorkflowId::new(2);
    let digest = WorkflowDigest::from_bytes([0x33; DIGEST_BYTES]);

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
    write_header_with_workflow(&journal, run, workflow_id, digest, 2000)?;

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(1),
        workflow: digest,
        slots: vec![0u8],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot)?;

    let policy = TrimPolicy {
        skip_noop_runs: true,
        retain_last_n_terminal: 10,
    };
    check_condition!(matches!(
        journal.trim_events_for_run(run, policy),
        Err(TrimError::DestructiveTrimDisabled { .. })
    ));
    Ok(())
}

#[test]
fn tail_replay_is_unchanged_after_refused_trim() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(3000);
    let digest = WorkflowDigest::from_bytes([0x44; DIGEST_BYTES]);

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
        seq: EventSeq::new(3),
        workflow: digest,
        slots: vec![0u8],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot)?;

    let before = journal.events_for_run(run)?;
    check_assert_eq!(before, events.iter().skip(4).cloned().collect::<Vec<_>>());
    check_condition!(matches!(
        journal.trim_events_for_run(run, TrimPolicy::default()),
        Err(TrimError::DestructiveTrimDisabled { .. })
    ));
    check_assert_eq!(journal.events_for_run(run)?, before);
    Ok(())
}
