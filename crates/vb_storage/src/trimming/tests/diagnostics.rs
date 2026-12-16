#[test]
fn trim_policy_default_includes_retention() {
    let policy = TrimPolicy::default();
    assert!(policy.skip_noop_runs);
    assert_eq!(policy.retain_last_n_terminal, 10);
}

#[test]
fn no_durable_snapshot_error_has_correct_diagnostic_code() {
    let err = TrimError::NoDurableSnapshot { run: RunId::new(1) };
    assert_eq!(err.diagnostic_code(), TrimError::NO_DURABLE_SNAPSHOT_CODE);
}

#[test]
fn retention_policy_blocks_error_has_correct_diagnostic_code() {
    let err = TrimError::RetentionPolicyBlocks { run: RunId::new(1) };
    assert_eq!(
        err.diagnostic_code(),
        TrimError::RETENTION_POLICY_BLOCKS_CODE
    );
}

#[test]
fn journal_wrapped_error_delegates_to_inner_diagnostic_code() {
    use crate::error::JournalError;

    let inner = JournalError::WrongRun {
        expected: RunId::new(1),
        actual: RunId::new(2),
    };
    let inner_code = inner.diagnostic_code();
    let err = TrimError::Journal(inner);
    assert_eq!(
        err.diagnostic_code(),
        inner_code,
        "TrimError::Journal must delegate to its inner JournalError diagnostic code"
    );
    assert_ne!(
        err.diagnostic_code(),
        JournalError::FJALL_CODE,
        "delegation must not fall back to the generic FJALL_CODE"
    );
}

#[test]
fn diagnostic_distinguishes_destructive_trim_from_no_snapshot() -> crate::test_assertions::TestResult
{
    let (_temp, journal) = temp_journal()?;
    let run_a = RunId::new(10_000);
    let run_b = RunId::new(10_001);
    let digest = WorkflowDigest::from_bytes([0x55; DIGEST_BYTES]);

    let events_a: Vec<JournalEvent> = (0..6u16)
        .map(|step| {
            let i = u64::from(step);
            if i == 0 {
                make_event(run_a, i)
            } else {
                make_step_started(run_a, i, step.saturating_sub(1))
            }
        })
        .collect();
    journal.append_strict_batch(&events_a)?;
    write_header(&journal, run_a, digest)?;
    let snapshot_a = RunSnapshot {
        run: run_a,
        seq: EventSeq::new(3),
        workflow: digest,
        slots: vec![0u8],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot_a)?;

    let events_b = [make_event(run_b, 0), make_step_started(run_b, 1, 0)];
    journal.append_strict_batch(&events_b)?;
    write_header(&journal, run_b, digest)?;

    let diag = journal.trim_eligibility_diagnostic(TrimPolicy::default())?;

    check_assert_eq!(diag.total_runs, 2, "should report 2 total runs");
    check_assert_eq!(diag.eligible_runs, 0);
    check_assert_eq!(diag.blocked_runs, 2);
    check_assert_eq!(diag.total_events_trimmable, 0);
    check_condition!(diag.runs.contains(&TrimEligibility::Blocked {
        run: run_a,
        blocker: TrimBlocker::DestructiveTrimDisabled,
    }));
    check_condition!(diag.runs.contains(&TrimEligibility::Blocked {
        run: run_b,
        blocker: TrimBlocker::NoDurableSnapshot,
    }));
    Ok(())
}

#[test]
fn diagnostic_reports_noop_safe_point_and_zero_trimmable_events()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(11_000);
    let digest = WorkflowDigest::from_bytes([0x66; DIGEST_BYTES]);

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
    write_header(&journal, run, digest)?;

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::ZERO,
        workflow: digest,
        slots: vec![0u8],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot)?;

    let diag = journal.trim_eligibility_diagnostic(TrimPolicy::default())?;

    let eligible = diag.runs.iter().find_map(|r| match r {
        TrimEligibility::Eligible {
            run: r,
            safe_point,
            events_trimmable,
        } if r == &run => Some((*safe_point, *events_trimmable)),
        _ => None,
    });
    let Some((safe_point, trimmable)) = eligible else {
        return Err(format!("run should be Eligible in diagnostic, got {:?}", diag.runs).into());
    };
    check_assert_eq!(safe_point, EventSeq::ZERO);
    check_assert_eq!(trimmable, 0);
    check_assert_eq!(diag.total_events_trimmable, 0);
    Ok(())
}

#[test]
fn diagnostic_blocks_run_without_durable_snapshot() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(12_000);
    let digest = WorkflowDigest::from_bytes([0x77; DIGEST_BYTES]);

    let events = [make_event(run, 0), make_step_started(run, 1, 0)];
    journal.append_strict_batch(&events)?;
    write_header(&journal, run, digest)?;

    let diag = journal.trim_eligibility_diagnostic(TrimPolicy::default())?;

    check_assert_eq!(diag.total_runs, 1);
    check_assert_eq!(diag.eligible_runs, 0);
    check_assert_eq!(diag.blocked_runs, 1);

    let blocked = diag.runs.first().ok_or("should have one run result")?;
    check_condition!(
        matches!(
            blocked,
                TrimEligibility::Blocked {
                    run: r,
                    blocker: TrimBlocker::NoDurableSnapshot,
                } if r == &run

        ),
        "run should be blocked by NoDurableSnapshot, got {:?}",
        blocked
    );
    Ok(())
}

#[test]
fn diagnostic_blocks_recent_terminal_run_under_retention() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(13_000);
    let workflow_id = WorkflowId::new(3);
    let digest = WorkflowDigest::from_bytes([0x88; DIGEST_BYTES]);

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
    write_header_with_workflow(&journal, run, workflow_id, digest, 13_000)?;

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
    let diag = journal.trim_eligibility_diagnostic(policy)?;

    check_assert_eq!(diag.total_runs, 1);
    check_assert_eq!(diag.eligible_runs, 0);
    check_assert_eq!(diag.blocked_runs, 1);

    let blocked = diag.runs.first().ok_or("should have one run result")?;
    check_condition!(
        matches!(
            blocked,
                TrimEligibility::Blocked {
                    run: r,
                    blocker: TrimBlocker::RetentionPolicy {
                        retain_last_n_terminal: 5,
                    },
                } if r == &run

        ),
        "run should be blocked by RetentionPolicy, got {:?}",
        blocked
    );
    Ok(())
}

#[test]
fn diagnostic_does_not_delete_events() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(15_000);
    let digest = WorkflowDigest::from_bytes([0xAA; DIGEST_BYTES]);

    let events: Vec<JournalEvent> = (0..5u16)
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
        seq: EventSeq::new(3),
        workflow: digest,
        slots: vec![0u8],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot)?;

    let before = journal.events_for_run_full(run)?;
    check_assert_eq!(before, events);

    let _diag = journal.trim_eligibility_diagnostic(TrimPolicy::default())?;

    check_assert_eq!(journal.events_for_run_full(run)?, before);
    Ok(())
}

#[test]
fn diagnostic_is_idempotent() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(16_000);
    let digest = WorkflowDigest::from_bytes([0xBB; DIGEST_BYTES]);

    let events: Vec<JournalEvent> = (0..4u16)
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

    let diag1 = journal.trim_eligibility_diagnostic(TrimPolicy::default())?;
    let diag2 = journal.trim_eligibility_diagnostic(TrimPolicy::default())?;

    check_assert_eq!(diag1.total_runs, diag2.total_runs);
    check_assert_eq!(diag1.eligible_runs, diag2.eligible_runs);
    check_assert_eq!(diag1.blocked_runs, diag2.blocked_runs);
    check_assert_eq!(diag1.total_events_trimmable, diag2.total_events_trimmable);
    check_assert_eq!(diag1.runs.len(), diag2.runs.len());
    for (a, b) in diag1.runs.iter().zip(diag2.runs.iter()) {
        check_assert_eq!(a, b, "diagnostic results should be identical across calls");
    }
    Ok(())
}

#[test]
fn diagnostic_returns_empty_for_empty_journal() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;

    let diag = journal.trim_eligibility_diagnostic(TrimPolicy::default())?;

    check_assert_eq!(diag.total_runs, 0);
    check_assert_eq!(diag.eligible_runs, 0);
    check_assert_eq!(diag.blocked_runs, 0);
    check_assert_eq!(diag.total_events_trimmable, 0);
    check_condition!(diag.runs.is_empty());
    Ok(())
}

#[test]
fn diagnostic_fails_closed_on_corrupt_snapshot_value() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let journal = FjallJournal::open(temp.path(), None)?;
    let run = RunId::new(17_000);
    let digest = WorkflowDigest::from_bytes([0xCC; DIGEST_BYTES]);

    let events = [make_event(run, 0), make_step_started(run, 1, 0)];
    journal.append_strict_batch(&events)?;
    let header = RunHeaderRecord {
        run,
        workflow_id: WorkflowId::new(0),
        compiled_digest: digest,
        status: 0,
        accepted_at_ms: 0,
    };
    journal.put_run_header(&header)?;

    let corrupt_key = crate::keys::run_snapshot_key(run, EventSeq::new(2))?;
    journal
        .run_snapshot
        .insert(corrupt_key.as_slice(), [0xDE, 0xAD, 0xBE, 0xEF])?;

    match journal.trim_eligibility_diagnostic(TrimPolicy::default()) {
        Err(JournalError::UnexpectedEof | JournalError::BadMagic { .. }) => Ok(()),
        Err(other) => Err(format!("expected corrupt snapshot decode error, got {other:?}").into()),
        Ok(diag) => {
            Err(format!("corrupt snapshot value must not report Eligible: {diag:?}").into())
        }
    }
}
