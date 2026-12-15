fn assert_migration_owner_refusal(
    runtime: &mut Runtime,
    source: usize,
    target: usize,
    charge: u64,
) -> proptest::test_runner::TestCaseResult {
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
    proptest::prop_assert_eq!(runtime.global_cost_usage(), charge);
    proptest::prop_assert_eq!(
        runtime
            .usage_snapshot()
            .tenants()
            .tenant_cost_usage(vb_core::ids::TenantId::new(281)),
        Ok(charge)
    );
    proptest::prop_assert_eq!(
        migration_pending(runtime, source, 28_001)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        1
    );
    proptest::prop_assert_eq!(
        migration_queue_depth(runtime, source)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        1
    );
    proptest::prop_assert_eq!(
        migration_queue_depth(runtime, target)
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        0
    );
    Ok(())
}

#[test]
fn migration_runtime_only_source_owner_refuses_without_losing_custody()
-> proptest::test_runner::TestCaseResult {
    let (mut runtime, cost, source, target) = migration_quota_fixture()?;
    let run = RunId::new(28_001);
    let shard = runtime
        .shards
        .get_mut(source)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("source shard"))?;
    shard.checked_out_run_insert(run)?;
    proptest::prop_assert_eq!(
        shard.runtime_state_insert(run, RuntimeState::Running),
        Ok(None)
    );
    shard.checked_out_run_remove(run);
    proptest::prop_assert!(!shard.run_state_contains(run));
    proptest::prop_assert!(!shard.checked_out_run_contains(run));
    proptest::prop_assert_eq!(shard.runtime_state_get(run), Some(RuntimeState::Running));
    assert_migration_owner_refusal(&mut runtime, source, target, cost)?;
    let shard = runtime
        .shards
        .get(source)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("source shard"))?;
    proptest::prop_assert_eq!(shard.runtime_state_get(run), Some(RuntimeState::Running));
    proptest::prop_assert!(!shard.run_state_contains(run));
    proptest::prop_assert!(!shard.checked_out_run_contains(run));
    assert_migration_front(
        &runtime,
        source,
        migration_expected_submit().map_err(proptest::test_runner::TestCaseError::fail)?,
        Some(cost),
    )?;
    Ok(())
}

#[test]
fn migration_orphan_charged_source_owner_refuses_without_releasing_charge()
-> proptest::test_runner::TestCaseResult {
    let (mut runtime, cost, source, target) = migration_quota_fixture()?;
    let run = RunId::new(28_001);
    let tenant = Some(vb_core::ids::TenantId::new(281));
    let shard = runtime
        .shards
        .get_mut(source)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("source shard"))?;
    shard.reserve_admission_quota(run, tenant, cost)?;
    proptest::prop_assert!(!shard.run_state_contains(run));
    proptest::prop_assert!(!shard.checked_out_run_contains(run));
    proptest::prop_assert_eq!(shard.runtime_state_get(run), None);
    proptest::prop_assert_eq!(shard.charged_quotas.get(&run), Some(&(tenant, cost)));
    let twice = cost
        .checked_mul(2)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("quota overflow"))?;
    proptest::prop_assert_eq!(runtime.global_cost_usage(), twice);
    assert_migration_owner_refusal(&mut runtime, source, target, twice)?;
    let shard = runtime
        .shards
        .get(source)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("source shard"))?;
    proptest::prop_assert_eq!(shard.charged_quotas.get(&run), Some(&(tenant, cost)));
    proptest::prop_assert!(!shard.run_state_contains(run));
    proptest::prop_assert!(!shard.checked_out_run_contains(run));
    proptest::prop_assert_eq!(shard.runtime_state_get(run), None);
    assert_migration_front(
        &runtime,
        source,
        migration_expected_submit().map_err(proptest::test_runner::TestCaseError::fail)?,
        Some(cost),
    )?;
    Ok(())
}

#[test]
fn migration_owned_activation_preflight_refusal_preserves_earlier_charged_command()
-> proptest::test_runner::TestCaseResult {
    let (mut runtime, cost, source, target) = migration_quota_fixture_with_capacity(4)?;
    let activation = crate::shard::ShardCommand::ActivateOwnedSubmission {
        run: RunId::new(28_009),
        expected_source_digest: WorkflowDigest::from_bytes([29; 32]),
    };
    runtime
        .shards
        .get(source)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("source shard"))?
        .command_queue
        .enqueue(activation.clone())?;
    enqueue_migration_inspect(&runtime, target, 28_003)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    for _ in 0..2 {
        proptest::prop_assert_eq!(
            runtime.tick_shard(
                shard_error_index(source),
                ShardDirective::Migrate {
                    target: shard_error_index(target),
                }
            ),
            Err(RuntimeError::UnsupportedOperation {
                operation: "owned_activation_strict_only"
            })
        );
        proptest::prop_assert_eq!(runtime.global_cost_usage(), cost);
        proptest::prop_assert_eq!(
            migration_queue_depth(&runtime, source)
                .map_err(proptest::test_runner::TestCaseError::fail)?,
            2
        );
        proptest::prop_assert_eq!(
            migration_queue_depth(&runtime, target)
                .map_err(proptest::test_runner::TestCaseError::fail)?,
            1
        );
        for id in [28_001, 28_009] {
            proptest::prop_assert_eq!(
                migration_pending(&runtime, source, id)
                    .map_err(proptest::test_runner::TestCaseError::fail)?,
                1
            );
            proptest::prop_assert_eq!(
                migration_pending(&runtime, target, id)
                    .map_err(proptest::test_runner::TestCaseError::fail)?,
                0
            );
        }
    }
    assert_migration_front(
        &runtime,
        source,
        migration_expected_submit().map_err(proptest::test_runner::TestCaseError::fail)?,
        Some(cost),
    )?;
    assert_migration_front(&runtime, source, activation, None)?;
    assert_migration_front(&runtime, target, migration_expected_inspect(28_003), None)?;
    Ok(())
}

#[test]
fn migration_source_terminal_marker_refuses_to_create_shadowed_target_owner()
-> proptest::test_runner::TestCaseResult {
    let (mut runtime, cost, source, target) = migration_quota_fixture()?;
    let run = RunId::new(28_001);
    runtime
        .shards
        .get_mut(source)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("source shard"))?
        .checked_out_run_insert(run)?;
    proptest::prop_assert_eq!(
        runtime
            .shards
            .get_mut(source)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("source shard"))?
            .terminal_runs_insert(run),
        Ok(true)
    );
    proptest::prop_assert!(
        !runtime
            .shards
            .get(source)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("source shard"))?
            .checked_out_run_contains(run)
    );
    assert_migration_owner_refusal(&mut runtime, source, target, cost)?;
    proptest::prop_assert!(
        runtime
            .shards
            .get(source)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("source shard"))?
            .terminal_runs_contains(run)
    );
    proptest::prop_assert!(
        !runtime
            .shards
            .get(target)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("target shard"))?
            .terminal_runs_contains(run)
    );
    assert_migration_front(
        &runtime,
        source,
        migration_expected_submit().map_err(proptest::test_runner::TestCaseError::fail)?,
        Some(cost),
    )?;
    Ok(())
}
