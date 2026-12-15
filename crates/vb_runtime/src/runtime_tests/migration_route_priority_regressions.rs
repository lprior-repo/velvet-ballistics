#[test]
fn materialized_terminal_owner_outranks_ambiguous_pending_placement()
-> proptest::test_runner::TestCaseResult {
    let count = NonZeroUsize::new(2)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("two shards"))?;
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(count, runtime_config())?;
    let run = RunId::new(28_001);
    let home = runtime.shard_index(run);
    let owner = if home == 0 { 1 } else { 0 };
    runtime
        .shards
        .get_mut(owner)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("owner shard"))?
        .checked_out_run_insert(run)?;
    proptest::prop_assert_eq!(
        runtime
            .shards
            .get_mut(owner)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("owner shard"))?
            .terminal_runs_insert(run),
        Ok(true)
    );
    proptest::prop_assert!(
        !runtime
            .shards
            .get(owner)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("owner shard"))?
            .checked_out_run_contains(run)
    );
    enqueue_migration_inspect(&runtime, home, run.get())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    enqueue_migration_inspect(&runtime, owner, run.get())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    runtime.inspect_run(run, 281)?;
    runtime
        .shard_for_mut(run)?
        .enqueue(crate::shard::ShardCommand::Inspect {
            run,
            correlation: 282,
        })?;
    proptest::prop_assert_eq!(
        migration_pending(&runtime, home, run.get())
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        1
    );
    proptest::prop_assert_eq!(
        migration_pending(&runtime, owner, run.get())
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        3
    );
    proptest::prop_assert_eq!(runtime.global_cost_usage(), 0);
    assert_migration_front(&runtime, owner, migration_expected_inspect(run.get()), None)?;
    assert_migration_front(
        &runtime,
        owner,
        crate::shard::ShardCommand::Inspect {
            run,
            correlation: 281,
        },
        None,
    )?;
    assert_migration_front(
        &runtime,
        owner,
        crate::shard::ShardCommand::Inspect {
            run,
            correlation: 282,
        },
        None,
    )?;
    assert_migration_front(&runtime, home, migration_expected_inspect(run.get()), None)?;
    Ok(())
}

#[test]
fn mutable_route_matches_unique_and_ambiguous_pending_placement()
-> proptest::test_runner::TestCaseResult {
    let count = NonZeroUsize::new(2)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("two shards"))?;
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(count, runtime_config())?;
    let run = RunId::new(28_001);
    let home = runtime.shard_index(run);
    let target = if home == 0 { 1 } else { 0 };
    enqueue_migration_inspect(&runtime, target, run.get())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    runtime
        .shard_for_mut(run)?
        .enqueue(crate::shard::ShardCommand::Inspect {
            run,
            correlation: 283,
        })?;
    proptest::prop_assert_eq!(
        migration_pending(&runtime, home, run.get())
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        0
    );
    proptest::prop_assert_eq!(
        migration_pending(&runtime, target, run.get())
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        2
    );
    enqueue_migration_inspect(&runtime, home, run.get())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(
        runtime.shard_for_mut(run).map(|_| ()),
        Err(RuntimeError::UnsupportedOperation {
            operation: "migration_pending_owner_ambiguous"
        })
    );
    proptest::prop_assert_eq!(
        runtime.shard_for(run).map(|_| ()),
        Err(RuntimeError::UnsupportedOperation {
            operation: "migration_pending_owner_ambiguous"
        })
    );
    proptest::prop_assert_eq!(
        migration_pending(&runtime, home, run.get())
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        1
    );
    proptest::prop_assert_eq!(
        migration_pending(&runtime, target, run.get())
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        2
    );
    proptest::prop_assert!(runtime.lookup_pending_action_ticket(run, 0).is_none());
    proptest::prop_assert!(
        runtime
            .lookup_pending_ask_ticket(run, StepIdx::ZERO)
            .is_none()
    );
    Ok(())
}
