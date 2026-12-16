#[test]
fn batch_trim_skips_retained_and_destructive_runs_without_changing_history()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let workflow_id = WorkflowId::new(0xCAFE);
    let digest = WorkflowDigest::from_bytes([0xC0; DIGEST_BYTES]);
    let older = RunId::new(1);
    let retained = RunId::new(2);
    let noop = RunId::new(3);
    write_terminal_run_with_snapshot(&journal, older, workflow_id, digest, 100)?;
    write_terminal_run_with_snapshot(&journal, retained, workflow_id, digest, 200)?;
    journal.append_journaled(&make_event(noop, 0))?;
    write_header_with_workflow(&journal, noop, workflow_id, digest, 300)?;
    journal.put_snapshot(&RunSnapshot {
        run: noop,
        seq: EventSeq::ZERO,
        workflow: digest,
        slots: vec![],
        taint: vec![],
    })?;
    let policy = TrimPolicy {
        retain_last_n_terminal: 1,
        ..TrimPolicy::default()
    };
    let before = (
        journal.events_for_run_full(older)?,
        journal.events_for_run_full(retained)?,
    );
    check_assert_eq!(
        journal.trim_all_eligible_runs(policy)?,
        vec![TrimmedRunResult {
            run: noop,
            deleted_count: 0,
            cutoff_seq: EventSeq::ZERO,
            status: TrimStatus::NoOp,
        }]
    );
    check_assert_eq!(
        (
            journal.events_for_run_full(older)?,
            journal.events_for_run_full(retained)?
        ),
        before
    );
    let diagnostic = journal.trim_eligibility_diagnostic(policy)?;
    check_condition!(diagnostic.runs.contains(&TrimEligibility::Blocked {
        run: older,
        blocker: TrimBlocker::DestructiveTrimDisabled,
    }));
    check_condition!(diagnostic.runs.contains(&TrimEligibility::Blocked {
        run: retained,
        blocker: TrimBlocker::RetentionPolicy {
            retain_last_n_terminal: 1
        },
    }));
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
    let event = make_event(run, 0);
    journal.append_journaled(&event)?;
    journal.put_snapshot(&snapshot)?;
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
    let event = make_event(run, 0);
    journal.append_journaled(&event)?;
    journal.put_snapshot(&snapshot)?;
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
        "failed trim must preserve the existing event"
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
    let event = make_event(run, 0);
    journal.append_journaled(&event)?;
    journal.put_snapshot(&snapshot)?;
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
