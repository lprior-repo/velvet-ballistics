#[cfg(not(kani))]
fn refused_failure_with_pending_step(
    run: RunId,
) -> Result<(Shard, std::sync::Arc<ToggleRefusingJournal>), proptest::test_runner::TestCaseError> {
    let journal = std::sync::Arc::new(ToggleRefusingJournal::new(true));
    let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;
    let mut state = two_slot_workflow()
        .and_then(|workflow| crate::shard::helpers::make_run_state(workflow, run))
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run state"))?;
    shard.checked_out_run_insert(run)?;
    state.frame.increment_executed()?;
    shard.keep_run(run, state)?;
    let mut state = shard.take_run_state(run)?;
    state.frame.increment_executed()?;
    proptest::prop_assert!(shard.fail_run_state(run, state).is_err());
    let refused = shard.counters().snapshot();
    proptest::prop_assert_eq!((refused.steps_executed, refused.runs_failed), (1, 0));
    Ok((shard, journal))
}

#[cfg(not(kani))]
#[test]
fn failure_retry_counts_only_steps_since_last_keep() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(80_112);
    let (mut shard, journal) = refused_failure_with_pending_step(run)?;
    let restored = shard.take_run_state(run)?;
    proptest::prop_assert_eq!(restored.frame.executed(), 2);
    journal.set_refuse(false);
    shard.fail_run_state(run, restored)?;
    let committed = shard.counters().snapshot();
    proptest::prop_assert_eq!((committed.steps_executed, committed.runs_failed), (2, 1));
    proptest::prop_assert!(!shard.run_state_contains(run));
    Ok(())
}

#[cfg(not(kani))]
#[test]
fn stop_after_refused_failure_counts_pending_delta_once() -> proptest::test_runner::TestCaseResult {
    for stop in [Shard::handle_cancel, Shard::handle_kill] {
        let run = RunId::new(80_113);
        let (mut shard, journal) = refused_failure_with_pending_step(run)?;
        proptest::prop_assert!(stop(&mut shard, run, None).is_err());
        proptest::prop_assert_eq!(shard.counters().snapshot().steps_executed, 1);
        journal.set_refuse(false);
        stop(&mut shard, run, None)?;
        stop(&mut shard, run, None)?;
        let committed = shard.counters().snapshot();
        proptest::prop_assert_eq!((committed.steps_executed, committed.runs_failed), (2, 1));
    }
    Ok(())
}
