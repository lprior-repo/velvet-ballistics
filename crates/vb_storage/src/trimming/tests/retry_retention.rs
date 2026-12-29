#[test]
fn reopened_retry_does_not_displace_the_last_terminal_run() -> crate::test_assertions::TestResult {
    let (temp, journal) = temp_journal()?;
    let run = RunId::new(42);
    let other = RunId::new(41);
    let digest = WorkflowDigest::from_bytes([0; DIGEST_BYTES]);
    for id in [other, run] {
        journal.append_strict_batch(&[
            make_event(id, 0),
            make_step_started(id, 1, 0),
            JournalEvent::RunFailedEvent {
                run: id,
                seq: EventSeq::new(2),
                attempt: 1,
            },
        ])?;
        write_header_with_workflow(&journal, id, WorkflowId::new(1), digest, id.get())?;
        journal.put_snapshot(&RunSnapshot {
            run: id,
            seq: EventSeq::new(1),
            workflow: digest,
            slots: vec![0],
            taint: vec![],
        })?;
    }
    journal.append_strict_batch(&[JournalEvent::RetryCheckpoint {
        run,
        seq: EventSeq::new(3),
        attempt: 1,
        step: StepIdx::new(0),
        payload_digest: *blake3::hash(&[7]).as_bytes(),
        payload: vec![7],
    }])?;
    check_condition!(journal.has_terminal_event(run)?);
    journal.append_strict_batch(&[JournalEvent::RunRetried {
        run,
        seq: EventSeq::new(4),
        timestamp: vb_core::UtcTimestamp::UNIX_EPOCH,
    }])?;
    let before = journal.events_for_run(other)?;
    drop(journal);
    let journal = FjallJournal::open(temp.path(), None)?;
    let policy = TrimPolicy {
        skip_noop_runs: true,
        retain_last_n_terminal: 1,
    };
    check_condition!(
        matches!(journal.trim_events_for_run(other, policy), Err(TrimError::RetentionPolicyBlocks {run}) if run == other)
    );
    check_condition!(matches!(
        journal.trim_events_for_run(run, policy),
        Err(TrimError::DestructiveTrimDisabled { .. })
    ));
    check_assert_eq!(journal.events_for_run(other)?, before);
    journal.append_strict_batch(&[JournalEvent::RunFinished {
        run,
        seq: EventSeq::new(5),
        attempt: 2,
        result: SlotIdx::new(0),
    }])?;
    check_condition!(matches!(
        journal.trim_events_for_run(run, policy),
        Err(TrimError::RetentionPolicyBlocks { .. })
    ));
    Ok(())
}
