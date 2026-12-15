fn assert_migration_lifecycle_charge(runtime: &Runtime, cost: u64) {
    assert_eq!(runtime.global_cost_usage(), cost);
    assert_eq!(
        runtime
            .usage_snapshot()
            .tenants()
            .tenant_cost_usage(vb_core::ids::TenantId::new(281)),
        Ok(cost)
    );
}

fn finish_migration_lifecycle(
    runtime: &mut Runtime,
    owner: usize,
) -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(28_001);
    proptest::prop_assert!(
        runtime
            .shards
            .get(owner)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("owner shard"))?
            .run_state_contains(run)
    );
    runtime.kill_run(run)?;
    proptest::prop_assert_eq!(
        runtime.tick_shard(shard_error_index(owner), ShardDirective::Continue),
        Ok(true)
    );
    assert_migration_lifecycle_charge(runtime, 0);
    proptest::prop_assert!(
        !runtime
            .shards
            .get(owner)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("owner shard"))?
            .run_state_contains(run)
    );
    proptest::prop_assert_eq!(
        migration_queue_depth(runtime, owner)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        0
    );
    Ok(())
}

#[test]
fn migration_reserved_submission_activates_once_and_releases_once()
-> proptest::test_runner::TestCaseResult {
    let (mut runtime, cost, source, target) = migration_quota_fixture()?;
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
    assert_migration_lifecycle_charge(&runtime, cost);
    proptest::prop_assert_eq!(
        runtime.tick_shard(shard_error_index(target), ShardDirective::Continue),
        Ok(true)
    );
    assert_migration_lifecycle_charge(&runtime, cost);
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_submitted, 1);
    proptest::prop_assert_eq!(
        migration_pending(&runtime, target, 28_001)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        0
    );
    finish_migration_lifecycle(&mut runtime, target)
}

#[test]
fn migration_unreserved_submission_charges_on_activation_then_releases()
-> proptest::test_runner::TestCaseResult {
    let count = NonZeroUsize::new(2)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("two shards"))?;
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(count, runtime_config())?;
    let workflow = suspended_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("suspended workflow"))?;
    let cost = vb_core::budget::AggregateResourceBudget::from_workflow(&workflow)?.max_cost_units;
    proptest::prop_assert!(cost > 0);
    runtime.set_resource_quotas(cost, cost)?;
    runtime
        .shards
        .get(0)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("source shard"))?
        .command_queue
        .enqueue(
            migration_expected_submit().map_err(proptest::test_runner::TestCaseError::fail)?,
        )?;
    assert_migration_lifecycle_charge(&runtime, 0);
    proptest::prop_assert_eq!(
        runtime.tick_shard(0, ShardDirective::Migrate { target: 1 }),
        Ok(false)
    );
    assert_migration_lifecycle_charge(&runtime, 0);
    proptest::prop_assert_eq!(runtime.tick_shard(1, ShardDirective::Continue), Ok(true));
    assert_migration_lifecycle_charge(&runtime, cost);
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_submitted, 1);
    finish_migration_lifecycle(&mut runtime, 1)
}

#[test]
fn migration_independent_duplicate_reservation_releases_only_rejected_charge()
-> proptest::test_runner::TestCaseResult {
    let (mut runtime, cost, source, target) = migration_quota_fixture_with_capacity(4)?;
    runtime
        .shards
        .get(target)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("target shard"))?
        .enqueue(
            migration_expected_submit().map_err(proptest::test_runner::TestCaseError::fail)?,
        )?;
    let twice = cost
        .checked_mul(2)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("quota overflow"))?;
    assert_migration_lifecycle_charge(&runtime, twice);
    proptest::prop_assert_eq!(
        runtime.tick_shard(
            shard_error_index(source),
            ShardDirective::Migrate {
                target: shard_error_index(target),
            }
        ),
        Ok(false)
    );
    assert_migration_lifecycle_charge(&runtime, twice);
    proptest::prop_assert_eq!(
        runtime.tick_shard(shard_error_index(target), ShardDirective::Continue),
        Ok(true)
    );
    assert_migration_lifecycle_charge(&runtime, twice);
    proptest::prop_assert_eq!(
        runtime.tick_shard(shard_error_index(target), ShardDirective::Continue),
        Err(RuntimeError::RunAlreadyExists)
    );
    assert_migration_lifecycle_charge(&runtime, cost);
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_submitted, 1);
    finish_migration_lifecycle(&mut runtime, target)
}

#[test]
fn migration_live_source_duplicate_refusal_preserves_owner_and_pending_action()
-> proptest::test_runner::TestCaseResult {
    let (mut runtime, cost, source, target) = migration_quota_fixture()?;
    let run = RunId::new(28_001);
    proptest::prop_assert_eq!(
        runtime.tick_shard(shard_error_index(source), ShardDirective::Continue),
        Ok(true)
    );
    proptest::prop_assert!(
        runtime
            .shards
            .get(source)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("source shard"))?
            .run_state_contains(run)
    );
    let before = runtime.snapshot_run(run, 281)?;
    let events = runtime.list_events(run)?;
    runtime
        .shards
        .get(source)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("source shard"))?
        .enqueue(
            migration_expected_submit().map_err(proptest::test_runner::TestCaseError::fail)?,
        )?;
    assert_migration_lifecycle_charge(&runtime, cost);
    let boundary = runtime.pending_boundary_snapshot(4);
    let owner_state = runtime
        .shards
        .get(source)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("source shard"))?
        .run_state_get(run)
        .cloned()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("live run state"))?;
    proptest::prop_assert_eq!(
        runtime.tick_shard(
            shard_error_index(source),
            ShardDirective::Migrate {
                target: shard_error_index(target),
            }
        ),
        Err(RuntimeError::UnsupportedOperation {
            operation: "migrate_source_run_owned"
        })
    );
    proptest::prop_assert_eq!(runtime.pending_boundary_snapshot(4), boundary);
    proptest::prop_assert_eq!(
        runtime
            .shards
            .get(source)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("source shard"))?
            .run_state_get(run),
        Some(&owner_state)
    );
    proptest::prop_assert_eq!(runtime.snapshot_run(run, 281)?, before);
    proptest::prop_assert_eq!(runtime.list_events(run)?, events);
    assert_migration_lifecycle_charge(&runtime, cost);
    proptest::prop_assert_eq!(
        migration_pending(&runtime, source, 28_001)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        1
    );
    proptest::prop_assert_eq!(
        migration_queue_depth(&runtime, target)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        0
    );
    proptest::prop_assert!(
        !runtime
            .shards
            .get(target)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("target shard"))?
            .run_state_contains(run)
    );
    proptest::prop_assert_eq!(
        runtime.tick_shard(shard_error_index(source), ShardDirective::Continue),
        Err(RuntimeError::RunAlreadyExists)
    );
    assert_migration_lifecycle_charge(&runtime, cost);
    finish_migration_lifecycle(&mut runtime, source)
}
