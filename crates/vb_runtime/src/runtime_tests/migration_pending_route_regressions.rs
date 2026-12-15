fn submit_public_migration_duplicate(runtime: &Runtime) -> Result<(), String> {
    submit_suspended_tenant(
        runtime,
        RunId::new(28_001),
        suspended_workflow().ok_or("suspended workflow")?,
        vb_core::ids::TenantId::new(281),
    )
    .map_err(|error| error.to_string())
}

#[test]
fn migrated_pending_public_duplicate_routes_to_destination_at_exact_quota()
-> proptest::test_runner::TestCaseResult {
    let (mut runtime, cost, source, target) = migration_quota_fixture_with_capacity(4)?;
    runtime.set_resource_quotas(cost, cost)?;
    proptest::prop_assert_eq!(
        runtime.tick_shard(
            shard_error_index(source),
            ShardDirective::Migrate {
                target: shard_error_index(target),
            }
        ),
        Ok(false)
    );
    submit_public_migration_duplicate(&runtime)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(runtime.global_cost_usage(), cost);
    proptest::prop_assert_eq!(
        runtime
            .usage_snapshot()
            .tenants()
            .tenant_cost_usage(vb_core::ids::TenantId::new(281)),
        Ok(cost)
    );
    proptest::prop_assert_eq!(
        migration_queue_depth(&runtime, source)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        0
    );
    proptest::prop_assert_eq!(
        migration_pending(&runtime, source, 28_001)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        0
    );
    proptest::prop_assert_eq!(
        migration_queue_depth(&runtime, target)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        2
    );
    proptest::prop_assert_eq!(
        migration_pending(&runtime, target, 28_001)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        2
    );
    assert_migration_front(
        &runtime,
        target,
        migration_expected_submit().map_err(proptest::test_runner::TestCaseError::fail)?,
        Some(cost),
    )?;
    assert_migration_front(
        &runtime,
        target,
        migration_expected_submit().map_err(proptest::test_runner::TestCaseError::fail)?,
        None,
    )?;
    Ok(())
}

#[test]
fn migrated_pending_public_duplicate_cannot_activate_two_shard_owners()
-> proptest::test_runner::TestCaseResult {
    let (mut runtime, cost, source, target) = migration_quota_fixture_with_capacity(4)?;
    let run = RunId::new(28_001);
    proptest::prop_assert_eq!(
        runtime.tick_shard(
            shard_error_index(source),
            ShardDirective::Migrate {
                target: shard_error_index(target),
            }
        ),
        Ok(false)
    );
    submit_public_migration_duplicate(&runtime)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let owners = runtime
        .shards
        .iter()
        .filter(|shard| shard.run_state_contains(run))
        .count();
    proptest::prop_assert_eq!(owners, 1, "one RunId must never activate on two shards");
    proptest::prop_assert!(
        !runtime
            .shards
            .get(source)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("source shard"))?
            .run_state_contains(run)
    );
    proptest::prop_assert!(
        runtime
            .shards
            .get(target)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("target shard"))?
            .run_state_contains(run)
    );
    proptest::prop_assert_eq!(runtime.global_cost_usage(), cost);
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_submitted, 1);
    proptest::prop_assert_eq!(
        runtime.tick_shard(shard_error_index(target), ShardDirective::Continue),
        Err(RuntimeError::RunAlreadyExists)
    );
    proptest::prop_assert_eq!(runtime.global_cost_usage(), cost);
    runtime.kill_run(run)?;
    proptest::prop_assert_eq!(
        runtime.tick_shard(shard_error_index(target), ShardDirective::Continue),
        Ok(true)
    );
    proptest::prop_assert_eq!(runtime.global_cost_usage(), 0);
    proptest::prop_assert_eq!(
        runtime
            .usage_snapshot()
            .tenants()
            .tenant_cost_usage(vb_core::ids::TenantId::new(281)),
        Ok(0)
    );
    proptest::prop_assert_eq!(
        runtime
            .shards
            .iter()
            .filter(|shard| shard.run_state_contains(run))
            .count(),
        0
    );
    Ok(())
}

#[test]
fn pending_unknown_control_guides_subsequent_public_submission_placement()
-> proptest::test_runner::TestCaseResult {
    let count = NonZeroUsize::new(2)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("two shards"))?;
    let runtime = Runtime::new_for_tests_and_benchmarks_only(count, runtime_config())?;
    let run = RunId::new(28_001);
    let home = runtime.shard_index(run);
    let target = if home == 0 { 1 } else { 0 };
    enqueue_migration_inspect(&runtime, target, 28_001)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(runtime.global_cost_usage(), 0);
    submit_public_migration_duplicate(&runtime)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let workflow = suspended_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("suspended workflow"))?;
    let cost = vb_core::budget::AggregateResourceBudget::from_workflow(&workflow)?.max_cost_units;
    proptest::prop_assert!(cost > 0);
    proptest::prop_assert_eq!(runtime.global_cost_usage(), cost);
    proptest::prop_assert_eq!(
        migration_pending(&runtime, home, 28_001)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        0
    );
    proptest::prop_assert_eq!(
        migration_pending(&runtime, target, 28_001)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        2
    );
    assert_migration_front(&runtime, target, migration_expected_inspect(28_001), None)?;
    assert_migration_front(
        &runtime,
        target,
        migration_expected_submit().map_err(proptest::test_runner::TestCaseError::fail)?,
        Some(cost),
    )?;
    Ok(())
}

#[test]
fn ambiguous_pending_placement_rejects_public_submission_without_mutation()
-> proptest::test_runner::TestCaseResult {
    let (runtime, cost, source, target) = migration_quota_fixture_with_capacity(4)?;
    enqueue_migration_inspect(&runtime, target, 28_001)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let workflow = suspended_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("suspended workflow"))?;
    proptest::prop_assert_eq!(
        submit_suspended_tenant(
            &runtime,
            RunId::new(28_001),
            workflow,
            vb_core::ids::TenantId::new(281)
        ),
        Err(RuntimeError::UnsupportedOperation {
            operation: "migration_pending_owner_ambiguous"
        })
    );
    proptest::prop_assert_eq!(runtime.global_cost_usage(), cost);
    proptest::prop_assert_eq!(
        migration_queue_depth(&runtime, source)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        1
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
        migration_pending(&runtime, target, 28_001)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        1
    );
    assert_migration_front(
        &runtime,
        source,
        migration_expected_submit().map_err(proptest::test_runner::TestCaseError::fail)?,
        Some(cost),
    )?;
    assert_migration_front(&runtime, target, migration_expected_inspect(28_001), None)?;
    Ok(())
}
