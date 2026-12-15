#[test]
fn single_shard_owner() -> proptest::test_runner::TestCaseResult {
    let mut owner = Shard::new(small_config())?;
    let mut other = Shard::new(small_config())?;
    let run = RunId::new(9_030);
    let workflow = require_workflow("suspended", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    submit_run(
        &mut owner,
        run,
        workflow,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    let state = owner.run_state_get(run).cloned().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("submitted run must remain owned")
    })?;

    proptest::prop_assert!(owner.run_state_contains(run));
    proptest::prop_assert_eq!(owner.active_run_count(), 1);
    let ticket = pending_ticket(&owner, run, StepIdx::ZERO, 1)?;
    proptest::prop_assert_eq!(ticket.run, run);
    proptest::prop_assert!(!other.run_state_contains(run));
    proptest::prop_assert_eq!(other.active_run_count(), 0);
    proptest::prop_assert_eq!(other.runtime_state_get(run), None);
    proptest::prop_assert_eq!(other.pending_action_get(run), None);
    proptest::prop_assert_eq!(other.pending_timer_get(run), None);
    let owners = [&owner, &other]
        .iter()
        .filter(|shard| shard.run_state_contains(run))
        .count();
    proptest::prop_assert_eq!(owners, 1);

    proptest::prop_assert_eq!(
        other.run_state_insert(run, state),
        Err(RuntimeError::RunNotFound)
    );
    proptest::prop_assert_eq!(
        other.pending_action_insert(run, make_ticket(run, StepIdx::ZERO, 1)),
        Err(RuntimeError::RunNotFound)
    );
    proptest::prop_assert_eq!(
        other.pending_timer_insert(run, guard_test_timer(PendingTimerKind::Wait)),
        Err(RuntimeError::RunNotFound)
    );

    proptest::prop_assert!(owner.run_state_contains(run));
    proptest::prop_assert_eq!(owner.active_run_count(), 1);
    proptest::prop_assert!(!other.run_state_contains(run));
    proptest::prop_assert_eq!(other.active_run_count(), 0);
    Ok(())
}

#[test]
fn single_shard_owner_checked_out_run_returns_only_to_owner()
-> proptest::test_runner::TestCaseResult {
    let mut owner = Shard::new(small_config())?;
    let mut other = Shard::new(small_config())?;
    let run = RunId::new(9_031);
    let workflow = require_workflow("suspended", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    submit_run(
        &mut owner,
        run,
        workflow,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    let state = owner.take_run_state(run).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("take_run_state failed: {error:?}"))
    })?;

    proptest::prop_assert!(owner.checked_out_run_contains(run));
    proptest::prop_assert!(!owner.run_state_contains(run));
    proptest::prop_assert_eq!(owner.active_run_count(), 1);
    proptest::prop_assert!(!other.checked_out_run_contains(run));

    proptest::prop_assert_eq!(
        other.run_state_insert(run, state.clone()),
        Err(RuntimeError::RunNotFound)
    );
    proptest::prop_assert_eq!(owner.run_state_insert(run, state), Ok(None));

    proptest::prop_assert!(owner.run_state_contains(run));
    proptest::prop_assert!(!owner.checked_out_run_contains(run));
    proptest::prop_assert_eq!(owner.active_run_count(), 1);
    proptest::prop_assert!(!other.run_state_contains(run));
    proptest::prop_assert_eq!(other.active_run_count(), 0);
    Ok(())
}
