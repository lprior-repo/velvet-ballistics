#[test]
fn latest_durable_snapshot_seq_reads_max_key_without_decoding_value()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(0x901);
    let digest = WorkflowDigest::from_bytes([0x91; DIGEST_BYTES]);

    for seq in [3u64, 9, 5, 1, 7] {
        let snapshot = RunSnapshot {
            run,
            seq: EventSeq::new(seq),
            workflow: digest,
            slots: vec![],
            taint: vec![],
        };
        journal.put_snapshot(&snapshot)?;
    }

    let latest = journal.latest_durable_snapshot_seq(run)?;
    check_assert_eq!(
        latest,
        Some(EventSeq::new(9)),
        "key-based lookup must return the highest seq from the snapshot prefix"
    );
    Ok(())
}

#[test]
fn latest_durable_snapshot_seq_returns_none_when_no_snapshots() -> crate::test_assertions::TestResult
{
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(0x902);

    let latest = journal.latest_durable_snapshot_seq(run)?;
    check_condition!(
        latest.is_none(),
        "no snapshots must yield None without scanning any value"
    );
    Ok(())
}

#[test]
fn latest_durable_snapshot_seq_does_not_decode_snapshot_value() -> crate::test_assertions::TestResult
{
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(0x903);

    let good_snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(7),
        workflow: WorkflowDigest::from_bytes([0x71; DIGEST_BYTES]),
        slots: vec![],
        taint: vec![],
    };
    journal.put_snapshot(&good_snapshot)?;

    let poison_key = crate::keys::run_snapshot_key(run, EventSeq::new(42))?;
    let poison_value: Vec<u8> = vec![0xDE, 0xAD, 0xBE, 0xEF];
    journal
        .run_snapshot
        .insert(poison_key.to_vec(), poison_value)?;

    let latest = journal.latest_durable_snapshot_seq(run)?;
    check_assert_eq!(
        latest,
        Some(EventSeq::new(42)),
        "highest seq in the prefix must be returned even when its value is undecodable; \
         a decode_record-based loop would have surfaced BadMagic instead"
    );
    Ok(())
}

#[test]
fn latest_durable_snapshot_seq_rejects_overlong_snapshot_key() -> crate::test_assertions::TestResult
{
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(0x904);
    let digest = WorkflowDigest::from_bytes([0x72; DIGEST_BYTES]);

    let good_snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(7),
        workflow: digest,
        slots: vec![],
        taint: vec![],
    };
    journal.put_snapshot(&good_snapshot)?;

    let mut overlong_key = crate::keys::run_snapshot_key(run, EventSeq::new(42))?.to_vec();
    overlong_key.push(0xAA);
    journal
        .run_snapshot
        .insert(overlong_key.clone(), vec![0xDE, 0xAD, 0xBE, 0xEF])?;

    let err = journal
        .latest_durable_snapshot_seq(run)
        .err()
        .ok_or("overlong snapshot key must fail closed")?;
    check_condition!(
        matches!(err, TrimError::IncompleteTrim { deleted_count: 0 }),
        "overlong snapshot key must surface IncompleteTrim with deleted_count=0, got {err:?}"
    );
    let loaded_good_snapshot = journal
        .snapshot(run, EventSeq::new(7))?
        .ok_or("good snapshot must remain after failed trim lookup")?;
    check_assert_eq!(
        loaded_good_snapshot,
        good_snapshot,
        "failed trim lookup must not alter the existing durable snapshot"
    );
    let poisoned_snapshot = journal.run_snapshot.get(overlong_key.as_slice())?;
    check_condition!(
        poisoned_snapshot.is_some(),
        "failed trim lookup must not mutate the overlong snapshot key"
    );
    Ok(())
}

#[test]
fn compute_retained_terminal_runs_matches_per_run_check() -> crate::test_assertions::TestResult {
    use vb_core::WorkflowId;

    let (_temp, journal) = temp_journal()?;
    let workflow_a = WorkflowId::new(0xA1);
    let workflow_b = WorkflowId::new(0xB1);

    let headers_a = [
        (RunId::new(0xA001), 100u64),
        (RunId::new(0xA002), 200),
        (RunId::new(0xA003), 300),
    ];
    let headers_b = [(RunId::new(0xB001), 400u64)];

    let placeholder = WorkflowDigest::from_bytes([0u8; DIGEST_BYTES]);
    for (run, ts) in headers_a.iter().chain(headers_b.iter()) {
        write_header_with_workflow(&journal, *run, workflow_a, placeholder, *ts)?;
        journal.append_journaled(&make_run_finished(*run, 0))?;
    }
    for (run, ts) in headers_b.iter() {
        write_header_with_workflow(&journal, *run, workflow_b, placeholder, *ts)?;
        journal.append_journaled(&make_run_finished(*run, 1))?;
    }

    let policy = TrimPolicy {
        retain_last_n_terminal: 2,
        ..TrimPolicy::default()
    };
    let retained = journal.compute_retained_terminal_runs(&policy)?;

    check_condition!(retained.contains(&RunId::new(0xA002)));
    check_condition!(retained.contains(&RunId::new(0xA003)));
    check_condition!(
        !retained.contains(&RunId::new(0xA001)),
        "oldest workflow-A run must not be retained"
    );
    check_condition!(retained.contains(&RunId::new(0xB001)));
    Ok(())
}

#[test]
fn compute_retained_terminal_runs_empty_when_retention_zero() -> crate::test_assertions::TestResult
{
    let (_temp, journal) = temp_journal()?;

    let policy = TrimPolicy {
        retain_last_n_terminal: 0,
        ..TrimPolicy::default()
    };
    let retained = journal.compute_retained_terminal_runs(&policy)?;
    check_condition!(
        retained.is_empty(),
        "zero retention policy must yield empty set without scanning"
    );
    Ok(())
}

#[test]
fn retained_terminal_runs_top_n_pure_helper_picks_newest_per_workflow() {
    let workflow_a = WorkflowId::new(0xA_AAAAA);
    let workflow_b = WorkflowId::new(0xB_BBBBB);

    let mut by_workflow: std::collections::BTreeMap<WorkflowId, Vec<(RunId, u64)>> =
        std::collections::BTreeMap::new();
    by_workflow.insert(
        workflow_a,
        vec![
            (RunId::new(0xA_0001), 100),
            (RunId::new(0xA_0002), 300),
            (RunId::new(0xA_0003), 200),
        ],
    );
    by_workflow.insert(
        workflow_b,
        vec![(RunId::new(0xB_0001), 50), (RunId::new(0xB_0002), 75)],
    );

    let retained = FjallJournal::retained_terminal_runs_top_n(by_workflow, 1);
    assert_eq!(retained.len(), 2, "one per workflow");
    assert!(retained.contains(&RunId::new(0xA_0002)));
    assert!(retained.contains(&RunId::new(0xB_0002)));
    assert!(!retained.contains(&RunId::new(0xA_0001)));
    assert!(!retained.contains(&RunId::new(0xA_0003)));
    assert!(!retained.contains(&RunId::new(0xB_0001)));
}

#[test]
fn retained_terminal_runs_top_n_pure_helper_zero_yields_empty() {
    let workflow_a = WorkflowId::new(0xA_AAAAA);
    let mut by_workflow: std::collections::BTreeMap<WorkflowId, Vec<(RunId, u64)>> =
        std::collections::BTreeMap::new();
    by_workflow.insert(
        workflow_a,
        vec![(RunId::new(0xA_0001), 100), (RunId::new(0xA_0002), 200)],
    );
    let retained = FjallJournal::retained_terminal_runs_top_n(by_workflow, 0);
    assert!(retained.is_empty(), "zero retention must short-circuit");
}

#[test]
fn retained_terminal_runs_top_n_pure_helper_top_n_larger_than_set_keeps_all() {
    let workflow_a = WorkflowId::new(0xA_AAAAA);
    let mut by_workflow: std::collections::BTreeMap<WorkflowId, Vec<(RunId, u64)>> =
        std::collections::BTreeMap::new();
    by_workflow.insert(
        workflow_a,
        vec![(RunId::new(0xA_0001), 100), (RunId::new(0xA_0002), 200)],
    );
    let retained = FjallJournal::retained_terminal_runs_top_n(by_workflow, 10);
    assert_eq!(retained.len(), 2, "top-N larger than set keeps all");
}
