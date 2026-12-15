#[test]
fn migration_failing_after_valid_prefix_restores_exact_source_and_target_fifos()
-> proptest::test_runner::TestCaseResult {
    let (mut runtime, cost, source, target) = migration_quota_fixture_with_capacity(8)?;
    enqueue_migration_inspect(&runtime, source, 28_002)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    enqueue_migration_inspect(&runtime, source, 28_003)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let blocker = migration_expected_inspect(28_003);
    runtime
        .shards
        .get(target)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("target shard"))?
        .command_queue
        .enqueue_with_limit(blocker.clone(), Some(1))?;
    proptest::prop_assert_eq!(
        migration_queue_depth(&runtime, source)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        3
    );
    proptest::prop_assert_eq!(
        migration_queue_depth(&runtime, target)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        1
    );

    let result = runtime.tick_shard(
        shard_error_index(source),
        ShardDirective::Migrate {
            target: shard_error_index(target),
        },
    );

    proptest::prop_assert!(
        matches!(result, Err(RuntimeError::PerRunQueueDepthExceeded {
            run, limit: 1, ..
        }) if run == RunId::new(28_003)),
        "unexpected migration result: {result:?}"
    );
    proptest::prop_assert_eq!(runtime.global_cost_usage(), cost);
    proptest::prop_assert_eq!(
        migration_queue_depth(&runtime, source)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        3
    );
    proptest::prop_assert_eq!(
        migration_queue_depth(&runtime, target)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        1
    );
    proptest::prop_assert_eq!(
        migration_pending(&runtime, source, 28_001)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        1
    );
    proptest::prop_assert_eq!(
        migration_pending(&runtime, source, 28_002)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        1
    );
    proptest::prop_assert_eq!(
        migration_pending(&runtime, source, 28_003)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        1
    );
    proptest::prop_assert_eq!(
        migration_pending(&runtime, target, 28_001)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        0
    );
    proptest::prop_assert_eq!(
        migration_pending(&runtime, target, 28_002)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        0
    );
    proptest::prop_assert_eq!(
        migration_pending(&runtime, target, 28_003)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        1
    );
    assert_migration_front(
        &runtime,
        source,
        migration_expected_submit().map_err(proptest::test_runner::TestCaseError::fail)?,
        Some(cost),
    )?;
    assert_migration_front(&runtime, source, migration_expected_inspect(28_002), None)?;
    assert_migration_front(&runtime, source, migration_expected_inspect(28_003), None)?;
    assert_migration_front(&runtime, target, blocker, None)?;
    Ok(())
}
