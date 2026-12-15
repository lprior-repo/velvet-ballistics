#[test]
fn trim_all_eligible_runs_batch_skips_retained_and_trims_others()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let workflow_id = WorkflowId::new(0xCAFE);
    let digest = WorkflowDigest::from_bytes([0xC0; DIGEST_BYTES]);

    for run_id in 1u64..=5 {
        write_terminal_run_with_snapshot(
            &journal,
            RunId::new(run_id),
            workflow_id,
            digest,
            run_id * 100,
        )?;
    }

    let policy = TrimPolicy {
        skip_noop_runs: true,
        retain_last_n_terminal: 3,
    };
    let results = journal.trim_all_eligible_runs(policy)?;

    let trimmed_runs: std::collections::HashSet<RunId> = results.iter().map(|r| r.run).collect();
    let expected_trimmed: std::collections::HashSet<RunId> =
        [RunId::new(1), RunId::new(2)].into_iter().collect();
    check_assert_eq!(
        trimmed_runs,
        expected_trimmed,
        "vb-uu31g / SC-005: batch trim must trim only the 2 oldest terminal \
         runs (runs 1 and 2); runs 3, 4, 5 are retained by the policy and must \
         not be touched. got={trimmed_runs:?}"
    );
    Ok(())
}

#[test]
fn trim_all_eligible_runs_batch_trims_non_terminal_alongside_terminal()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let workflow_id = WorkflowId::new(0xBEEF);
    let digest = WorkflowDigest::from_bytes([0xBE; DIGEST_BYTES]);

    for run_id in 1u64..=3 {
        write_terminal_run_with_snapshot(
            &journal,
            RunId::new(run_id),
            workflow_id,
            digest,
            run_id * 100,
        )?;
    }
    write_non_terminal_run_with_snapshot(&journal, RunId::new(4), workflow_id, digest, 4_000)?;

    let policy = TrimPolicy {
        skip_noop_runs: true,
        retain_last_n_terminal: 2,
    };
    let results = journal.trim_all_eligible_runs(policy)?;

    let trimmed_runs: std::collections::HashSet<RunId> = results.iter().map(|r| r.run).collect();
    let expected_trimmed: std::collections::HashSet<RunId> =
        [RunId::new(1), RunId::new(4)].into_iter().collect();
    check_assert_eq!(
        trimmed_runs,
        expected_trimmed,
        "vb-uu31g / SC-005: batch trim must trim the unprotected oldest \
         terminal run (1) and the non-terminal run (4); runs 2 and 3 must \
         be skipped via the precomputed retained set. got={trimmed_runs:?}"
    );

    let retained_after = journal.compute_retained_terminal_runs(&policy)?;
    check_condition!(
        retained_after.contains(&RunId::new(2)),
        "vb-uu31g / SC-005: protected terminal run 2 must remain retained \
         after the batch trim (events must still be intact)"
    );
    check_condition!(
        retained_after.contains(&RunId::new(3)),
        "vb-uu31g / SC-005: protected terminal run 3 must remain retained \
         after the batch trim (events must still be intact)"
    );
    check_condition!(
        !retained_after.contains(&RunId::new(1)),
        "vb-uu31g / SC-005: trimmed terminal run 1 must no longer be retained \
         after its events were deleted by the batch trim"
    );
    Ok(())
}

#[test]
fn trim_all_eligible_runs_batch_skip_no_snapshot_still_skipped()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let workflow_id = WorkflowId::new(0xDEAD);
    let digest = WorkflowDigest::from_bytes([0xDE; DIGEST_BYTES]);

    write_terminal_run_with_snapshot(&journal, RunId::new(100), workflow_id, digest, 10_000)?;
    write_terminal_run_with_snapshot(&journal, RunId::new(200), workflow_id, digest, 20_000)?;
    let events: Vec<JournalEvent> = (0..3u16)
        .map(|step| {
            let i = u64::from(step);
            if i == 0 {
                make_event(RunId::new(300), i)
            } else if i == 2 {
                make_run_finished(RunId::new(300), i)
            } else {
                make_step_started(RunId::new(300), i, step.saturating_sub(1))
            }
        })
        .collect();
    journal.append_strict_batch(&events)?;
    write_header_with_workflow(&journal, RunId::new(300), workflow_id, digest, 30_000)?;

    let policy = TrimPolicy {
        skip_noop_runs: true,
        retain_last_n_terminal: 1,
    };
    let results = journal.trim_all_eligible_runs(policy)?;

    let trimmed_runs: std::collections::HashSet<RunId> = results.iter().map(|r| r.run).collect();
    let expected_trimmed: std::collections::HashSet<RunId> =
        [RunId::new(100), RunId::new(200)].into_iter().collect();
    check_assert_eq!(
        trimmed_runs,
        expected_trimmed,
        "vb-uu31g / SC-005: only the unprotected terminal runs with snapshots \
         (100 and 200) should be trimmed; run 300 must surface NoDurableSnapshot \
         and be skipped, not silently trimmed. got={trimmed_runs:?}"
    );

    let event_key_seq2 = crate::keys::run_event_key(RunId::new(300), EventSeq::new(2))?;
    let still_present = journal.events.get(event_key_seq2.as_slice())?;
    check_condition!(
        still_present.is_some(),
        "vb-uu31g / SC-005: no-snapshot run 300 must keep its RunFinished \
         event intact — a missing entry would mean the batch silently \
         trimmed past the NoDurableSnapshot guard"
    );
    Ok(())
}

#[test]
fn trim_events_for_run_fails_closed_on_malformed_event_key() -> crate::test_assertions::TestResult {
    use crate::constants::PREFIX_RUN_EVENT;

    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(0x7A01);

    let digest = WorkflowDigest::from_bytes([0x77; DIGEST_BYTES]);
    write_header(&journal, run, digest)?;
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(3),
        workflow: digest,
        slots: vec![],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot)?;

    let event = make_event(run, 0);
    journal.append_journaled(&event)?;
    let event_key = crate::keys::run_event_key(run, EventSeq::new(0))?;
    let before_event_bytes = journal
        .events
        .get(event_key.as_slice())?
        .ok_or("event must exist before failed trim")?
        .to_vec();

    let mut short_key = [0u8; 9];
    short_key[0] = PREFIX_RUN_EVENT;
    short_key[1..9].copy_from_slice(&run.get().to_be_bytes());
    let real_value = crate::codec::encode_record(
        crate::constants::MAGIC_JOURNAL_EVENT,
        crate::records::RecordKind::RunAccepted,
        0,
        &make_event(run, 0),
        crate::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    journal
        .events
        .insert(short_key.to_vec(), real_value.clone())?;

    let policy = TrimPolicy::default();
    let err = journal
        .trim_events_for_run(run, policy)
        .err()
        .ok_or("short key must fail closed")?;
    check_condition!(
        matches!(err, TrimError::IncompleteTrim { deleted_count: 0 }),
        "short event key must surface IncompleteTrim with deleted_count=0, got {err:?}"
    );
    let after_event_bytes = journal
        .events
        .get(event_key.as_slice())?
        .ok_or("event must remain after failed trim")?
        .to_vec();
    check_assert_eq!(
        after_event_bytes,
        before_event_bytes,
        "failed trim must not delete or rewrite the existing event"
    );
    let after_short_key = journal
        .events
        .get(short_key.as_slice())?
        .ok_or("short key must remain after failed trim")?
        .to_vec();
    check_assert_eq!(
        after_short_key,
        real_value,
        "failed trim must leave the malformed short key bytes unchanged"
    );
    Ok(())
}

#[test]
fn trim_events_for_run_fails_closed_on_overlong_event_key() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(0x7A11);

    let digest = WorkflowDigest::from_bytes([0x79; DIGEST_BYTES]);
    write_header(&journal, run, digest)?;
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(3),
        workflow: digest,
        slots: vec![],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot)?;

    let event = make_event(run, 0);
    journal.append_journaled(&event)?;
    let event_key = crate::keys::run_event_key(run, EventSeq::new(0))?;
    let before_event_bytes = journal
        .events
        .get(event_key.as_slice())?
        .ok_or("event must exist before failed trim")?
        .to_vec();

    let mut overlong_key = crate::keys::run_event_key(run, EventSeq::new(1))?.to_vec();
    overlong_key.push(0xAA);
    let real_value = crate::codec::encode_record(
        crate::constants::MAGIC_JOURNAL_EVENT,
        crate::records::RecordKind::RunAccepted,
        1,
        &make_event(run, 1),
        crate::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    journal
        .events
        .insert(overlong_key.clone(), real_value.clone())?;

    let policy = TrimPolicy {
        skip_noop_runs: true,
        retain_last_n_terminal: 0,
    };
    let err = journal
        .trim_events_for_run(run, policy)
        .err()
        .ok_or("overlong key must fail closed")?;
    check_condition!(
        matches!(err, TrimError::IncompleteTrim { deleted_count: 1 }),
        "overlong event key must surface IncompleteTrim with deleted_count=1, got {err:?}"
    );
    let after_event_bytes = journal
        .events
        .get(event_key.as_slice())?
        .ok_or("event must remain after failed trim")?
        .to_vec();
    check_assert_eq!(
        after_event_bytes,
        before_event_bytes,
        "failed trim must not commit queued deletion of the existing event"
    );
    let after_overlong_key = journal
        .events
        .get(overlong_key.as_slice())?
        .ok_or("overlong key must remain after failed trim")?
        .to_vec();
    check_assert_eq!(
        after_overlong_key,
        real_value,
        "failed trim must leave the malformed overlong key bytes unchanged"
    );
    Ok(())
}

#[test]
fn trim_eligibility_diagnostic_fails_closed_on_malformed_event_key()
-> crate::test_assertions::TestResult {
    use crate::constants::PREFIX_RUN_EVENT;

    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(0x7A02);

    let digest = WorkflowDigest::from_bytes([0x78; DIGEST_BYTES]);
    write_header(&journal, run, digest)?;
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(3),
        workflow: digest,
        slots: vec![],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot)?;

    let event = make_event(run, 0);
    journal.append_journaled(&event)?;
    let event_key = crate::keys::run_event_key(run, EventSeq::new(0))?;
    let before_event_bytes = journal
        .events
        .get(event_key.as_slice())?
        .ok_or("event must exist before diagnostic")?
        .to_vec();

    let mut short_key = [0u8; 9];
    short_key[0] = PREFIX_RUN_EVENT;
    short_key[1..9].copy_from_slice(&run.get().to_be_bytes());
    let real_value = crate::codec::encode_record(
        crate::constants::MAGIC_JOURNAL_EVENT,
        crate::records::RecordKind::RunAccepted,
        0,
        &make_event(run, 0),
        crate::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    journal
        .events
        .insert(short_key.to_vec(), real_value.clone())?;

    let policy = TrimPolicy::default();
    let err = journal
        .trim_eligibility_diagnostic(policy)
        .err()
        .ok_or("short key must fail closed")?;
    let converted = match err {
        JournalError::Trim(inner) => *inner,
        other => {
            return Err(
                format!("trim diagnostic must wrap as JournalError::Trim, got {other:?}").into(),
            );
        }
    };
    check_condition!(
        matches!(converted, TrimError::IncompleteTrim { deleted_count: 0 }),
        "trim diagnostic must surface IncompleteTrim with deleted_count=0, got {converted:?}"
    );
    let after_event_bytes = journal
        .events
        .get(event_key.as_slice())?
        .ok_or("event must remain after failed diagnostic")?
        .to_vec();
    check_assert_eq!(
        after_event_bytes,
        before_event_bytes,
        "failed trim diagnostic must not mutate existing event bytes"
    );
    let after_short_key = journal
        .events
        .get(short_key.as_slice())?
        .ok_or("short key must remain after failed diagnostic")?
        .to_vec();
    check_assert_eq!(
        after_short_key,
        real_value,
        "failed trim diagnostic must leave malformed key bytes unchanged"
    );
    Ok(())
}
