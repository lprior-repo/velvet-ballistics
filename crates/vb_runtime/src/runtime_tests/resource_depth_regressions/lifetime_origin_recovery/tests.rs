#[test]
fn cold_recovery_rejects_missing_budget_origin_before_publication()
-> proptest::test_runner::TestCaseResult {
    let now = crate::shard::helpers::wall_clock_millis_since_epoch()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("clock unavailable"))?;
    let run = vb_core::RunId::new(920);
    let (directory, journal) = missing_origin_journal_for_run(run, now)?;
    let last_seq = 1;
    let raw_before = raw_run_rows(journal.as_ref(), run, last_seq)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    drop(journal);
    let reopened = Arc::new(vb_storage::FjallJournal::open(directory.path(), None)?);
    let runtime = relaxed_runtime_for_journal(Arc::clone(&reopened))?;
    let pending = runtime.pending_boundary_snapshot(8);
    proptest::prop_assert!(
        matches!(
            runtime.recover_product(run),
            Err(RuntimeError::RecoveryCannotResume { reason }) if reason == "budget_origin_missing"
        ),
        "assertion failed: {}",
        stringify!(matches!(
            runtime.recover_product(run),
            Err(RuntimeError::RecoveryCannotResume { reason }) if reason == "budget_origin_missing"
        ))
    );
    proptest::prop_assert_eq!(&runtime.pending_boundary_snapshot(8), &pending);
    proptest::prop_assert!(
        matches!(
            runtime.snapshot_run(run, 1),
            Ok(crate::shard::InspectResponse::NotFound { run: found, .. }) if found == run
        ),
        "assertion failed: {}",
        stringify!(matches!(
            runtime.snapshot_run(run, 1),
            Ok(crate::shard::InspectResponse::NotFound { run: found, .. }) if found == run
        ))
    );
    proptest::prop_assert_eq!(
        &raw_run_rows(reopened.as_ref(), run, last_seq)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        &raw_before
    );
    proptest::prop_assert!(
        matches!(
            runtime.recover_and_resume(run),
            Err(RuntimeError::RecoveryCannotResume { reason }) if reason == "budget_origin_missing"
        ),
        "assertion failed: {}",
        stringify!(matches!(
            runtime.recover_and_resume(run),
            Err(RuntimeError::RecoveryCannotResume { reason }) if reason == "budget_origin_missing"
        ))
    );
    proptest::prop_assert_eq!(runtime.pending_boundary_snapshot(8), pending);
    proptest::prop_assert_eq!(
        raw_run_rows(reopened.as_ref(), run, last_seq)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        raw_before
    );
    Ok(())
}

#[test]
fn cold_recovery_rejects_duplicate_budget_origin_before_publication()
-> proptest::test_runner::TestCaseResult {
    assert_public_origin_refusal(
        OriginMutation::Duplicate,
        expected_origin_error(OriginMutation::Duplicate),
    )
}

#[test]
fn cold_recovery_rejects_late_budget_origin_before_publication()
-> proptest::test_runner::TestCaseResult {
    assert_public_origin_refusal(
        OriginMutation::Late,
        expected_origin_error(OriginMutation::Late),
    )
}

#[test]
fn cold_recovery_accepts_a_budget_origin_later_than_the_clock()
-> proptest::test_runner::TestCaseResult {
    assert_future_origin_recovers()
}

#[test]
fn cold_recovery_rejects_expired_budget_origin_before_publication()
-> proptest::test_runner::TestCaseResult {
    assert_expired_origin_refusal()
}

fn assert_future_origin_recovers() -> proptest::test_runner::TestCaseResult {
    let now = crate::shard::helpers::wall_clock_millis_since_epoch()
        .ok_or("clock unavailable")
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = vb_core::RunId::new(921);
    let (_directory, journal, _) =
        owned_journal_for_run(run, now).map_err(proptest::test_runner::TestCaseError::fail)?;
    let runtime = strict_runtime_for_owned_journal(Arc::clone(&journal))?;
    let _restore_clock = RestoreOriginClock;
    crate::shard::helpers::timer::install_wall_clock_millis_for_test(now);
    let on_time = runtime.recover_product(run)?;
    crate::shard::helpers::timer::install_wall_clock_millis_for_test(now.saturating_sub(1));
    proptest::prop_assert_eq!(runtime.recover_product(run)?, on_time);
    Ok(())
}

fn assert_expired_origin_refusal() -> proptest::test_runner::TestCaseResult {
    let now = crate::shard::helpers::wall_clock_millis_since_epoch()
        .ok_or("clock unavailable")
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = vb_core::RunId::new(922);
    let (directory, journal, _) =
        owned_journal_for_run(run, now).map_err(proptest::test_runner::TestCaseError::fail)?;
    assert_public_origin_refusal_with_clock(directory, journal, run, now, "run_lifetime_expired")
}

fn assert_public_origin_refusal_with_clock(
    directory: tempfile::TempDir,
    journal: Arc<vb_storage::FjallJournal>,
    run: vb_core::RunId,
    now: u64,
    reason: &'static str,
) -> proptest::test_runner::TestCaseResult {
    let last_seq = 3;
    let raw_before = raw_run_rows(journal.as_ref(), run, last_seq)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    drop(journal);
    let reopened = Arc::new(vb_storage::FjallJournal::open(directory.path(), None)?);
    let _restore_clock = RestoreOriginClock;
    let recovery_clock = now
        .checked_add(31 * 24 * 60 * 60 * 1_000)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expired clock overflow"))?;
    crate::shard::helpers::timer::install_wall_clock_millis_for_test(recovery_clock);
    let runtime = strict_runtime_for_owned_journal(Arc::clone(&reopened))?;
    let pending = runtime.pending_boundary_snapshot(8);
    proptest::prop_assert!(
        matches!(
            runtime.recover_product(run),
            Err(RuntimeError::RecoveryCannotResume { reason: found }) if found == reason
        ),
        "assertion failed: {}",
        stringify!(matches!(
            runtime.recover_product(run),
            Err(RuntimeError::RecoveryCannotResume { reason: found }) if found == reason
        ))
    );
    proptest::prop_assert_eq!(&runtime.pending_boundary_snapshot(8), &pending);
    proptest::prop_assert!(
        matches!(
            runtime.snapshot_run(run, 1),
            Ok(crate::shard::InspectResponse::NotFound { run: found, .. }) if found == run
        ),
        "assertion failed: {}",
        stringify!(matches!(
            runtime.snapshot_run(run, 1),
            Ok(crate::shard::InspectResponse::NotFound { run: found, .. }) if found == run
        ))
    );
    proptest::prop_assert_eq!(
        &raw_run_rows(reopened.as_ref(), run, last_seq)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        &raw_before
    );
    proptest::prop_assert!(
        matches!(
            runtime.recover_and_resume(run),
            Err(RuntimeError::RecoveryCannotResume { reason: found }) if found == reason
        ),
        "assertion failed: {}",
        stringify!(matches!(
            runtime.recover_and_resume(run),
            Err(RuntimeError::RecoveryCannotResume { reason: found }) if found == reason
        ))
    );
    proptest::prop_assert_eq!(runtime.pending_boundary_snapshot(8), pending);
    proptest::prop_assert_eq!(
        raw_run_rows(reopened.as_ref(), run, last_seq)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        raw_before
    );
    Ok(())
}
