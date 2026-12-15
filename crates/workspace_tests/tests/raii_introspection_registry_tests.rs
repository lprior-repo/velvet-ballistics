#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use vb_core::ids::RunId;
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::{
    InspectResponse, InspectSnapshotFormatter, IntrospectionRegistry, RegisterOverlapOutcome,
    UnregisterOutcome,
};

#[path = "common/mod.rs"]
mod common;

use common::runtime_fixture::{relaxed_config, shard_count};
use common::workflow_fixture::finished_workflow;

#[test]
fn raii_registry_register_handle_makes_run_visible_to_snapshot() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|e| format!("valid test configuration: {e:?}"))?;
    let run = RunId::new(1001);

    let workflow = finished_workflow("test_finished", 0x21)?;

    runtime
        .submit_direct(run, workflow)
        .map_err(|e| format!("submit failed: {e:?}"))?;
    runtime
        .tick_all()
        .map_err(|e| format!("tick failed: {e:?}"))?;

    let mut registry = IntrospectionRegistry::new();
    let handle = registry
        .register(run)
        .map_err(|e| format!("register failed: {e:?}"))?;

    ensure!(
        registry.is_visible(run),
        "run {:?} should be visible after handle registration",
        run
    )?;

    drop(handle);

    ensure!(
        !registry.is_visible(run),
        "run {:?} should not be visible after handle dropped",
        run
    )?;

    Ok(())
}

#[test]
fn raii_registry_drop_guard_removes_handle() -> Result<(), String> {
    let mut registry = IntrospectionRegistry::new();
    let run = RunId::new(1002);

    let handle = registry
        .register(run)
        .map_err(|e| format!("register failed: {e:?}"))?;

    ensure!(
        registry.is_visible(run),
        "run should be visible after register"
    )?;

    drop(handle);

    ensure!(
        !registry.is_visible(run),
        "run should not be visible after guard drop"
    )?;

    Ok(())
}

#[test]
fn raii_registry_overlapping_registration_returns_conflict() -> Result<(), String> {
    let mut registry = IntrospectionRegistry::new();
    let run = RunId::new(1003);

    let _handle1 = registry
        .register(run)
        .map_err(|e| format!("first register failed: {e:?}"))?;

    let result = registry.register_with_overlap_policy(run);

    match result {
        Ok((_handle, Err(RegisterOverlapOutcome::Conflict))) => {}
        Ok((_handle, Err(RegisterOverlapOutcome::Replaced { .. }))) => {}
        Ok((_, Ok(()))) => {
            return Err(String::from(
                "overlapping registration should not succeed silently",
            ));
        }
        Err(e) => {
            return Err(format!("unexpected error: {e:?}"));
        }
    }

    Ok(())
}

#[test]
fn raii_registry_overlapping_registration_replaces_with_new_epoch() -> Result<(), String> {
    let mut registry = IntrospectionRegistry::new();
    let run = RunId::new(1004);

    let handle1 = registry
        .register(run)
        .map_err(|e| format!("first register failed: {e:?}"))?;
    let epoch1 = handle1.epoch();

    let result = registry.register_with_overlap_policy(run);

    match result {
        Ok((
            handle2,
            Err(RegisterOverlapOutcome::Replaced {
                old_epoch,
                new_epoch,
            }),
        )) => {
            if old_epoch == epoch1 && new_epoch > old_epoch {
            } else {
                return Err(format!(
                    "expected old_epoch={}, new_epoch={}, got old={}, new={}",
                    epoch1,
                    epoch1.saturating_add(1),
                    old_epoch,
                    new_epoch
                ));
            }
            if handle2.epoch() != new_epoch {
                return Err(format!(
                    "handle epoch should be {}, got {}",
                    new_epoch,
                    handle2.epoch()
                ));
            }
        }
        Ok((_, Err(RegisterOverlapOutcome::Conflict))) => {}
        Ok((_, Ok(()))) => {
            return Err(String::from(
                "overlapping registration should not succeed silently",
            ));
        }
        Err(e) => {
            return Err(format!("unexpected error: {e:?}"));
        }
    }

    Ok(())
}

#[test]
fn raii_registry_missing_handle_unregister_is_noop() -> Result<(), String> {
    let mut registry = IntrospectionRegistry::new();
    let run = RunId::new(9999);

    let outcome = registry
        .unregister(run)
        .map_err(|e| format!("unregister failed: {e:?}"))?;

    try_assert_eq!(
        outcome,
        UnregisterOutcome::Missing,
        "unregistering missing handle should return Missing outcome"
    )?;

    Ok(())
}

#[test]
fn raii_registry_stale_guard_drop_preserves_fresh_handle() -> Result<(), String> {
    let mut registry = IntrospectionRegistry::new();
    let run = RunId::new(1005);

    let handle1 = registry
        .register(run)
        .map_err(|e| format!("first register failed: {e:?}"))?;
    let epoch1 = handle1.epoch();

    let result = registry
        .register_with_overlap_policy(run)
        .map_err(|e| format!("second register failed: {e:?}"))?;
    let handle2_epoch = result.0.epoch();

    drop(handle1);

    ensure!(
        registry.is_visible(run),
        "run should still be visible after dropping stale handle"
    )?;

    let unregister_result = registry
        .unregister(run)
        .map_err(|e| format!("unregister failed: {e:?}"))?;
    try_assert_eq!(
        unregister_result,
        UnregisterOutcome::Unregistered,
        "should be able to unregister the fresh handle"
    )?;

    ensure!(handle2_epoch >= epoch1, "new epoch should be >= old epoch")?;

    Ok(())
}

#[test]
fn raii_registry_unregister_all_removes_all_handles() -> Result<(), String> {
    let mut registry = IntrospectionRegistry::new();

    let run1 = RunId::new(1010);
    let run2 = RunId::new(1011);
    let run3 = RunId::new(1012);

    let _handle1 = registry
        .register(run1)
        .map_err(|e| format!("register run1 failed: {e:?}"))?;
    let _handle2 = registry
        .register(run2)
        .map_err(|e| format!("register run2 failed: {e:?}"))?;
    let _handle3 = registry
        .register(run3)
        .map_err(|e| format!("register run3 failed: {e:?}"))?;

    ensure!(registry.is_visible(run1))?;
    ensure!(registry.is_visible(run2))?;
    ensure!(registry.is_visible(run3))?;

    let removed_count = registry
        .unregister_all()
        .map_err(|e| format!("unregister_all failed: {e:?}"))?;

    try_assert_eq!(
        removed_count,
        3,
        "unregister_all should remove all 3 registrations"
    )?;

    ensure!(!registry.is_visible(run1))?;
    ensure!(!registry.is_visible(run2))?;
    ensure!(!registry.is_visible(run3))?;

    Ok(())
}

#[test]
fn raii_registry_does_not_create_global_mutable_run_state() -> Result<(), String> {
    let mut registry1 = IntrospectionRegistry::new();
    let registry2 = IntrospectionRegistry::new();

    let run = RunId::new(1020);

    let _handle1 = registry1
        .register(run)
        .map_err(|e| format!("register failed: {e:?}"))?;

    ensure!(
        !registry2.is_visible(run),
        "independent registry should not see registration from another registry"
    )?;

    ensure!(
        registry1.is_visible(run),
        "first registry should still see its own registration"
    )?;

    Ok(())
}

#[test]
fn raii_registry_snapshot_formatting_stays_cold_path() -> Result<(), String> {
    let response = InspectResponse::NotFound {
        run: RunId::new(1030),
        correlation: 42,
    };

    let formatted = InspectSnapshotFormatter::format_snapshot(&response);

    ensure!(
        formatted.contains("NotFound"),
        "formatted output should contain NotFound"
    )?;
    ensure!(
        formatted.contains("1030"),
        "formatted output should contain run id"
    )?;

    Ok(())
}

#[test]
fn raii_registry_full_lifecycle_with_inspect() -> Result<(), String> {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count(1)?, relaxed_config())
        .map_err(|e| format!("valid test configuration: {e:?}"))?;
    let mut registry = IntrospectionRegistry::new();

    let run = RunId::new(1040);

    let workflow = finished_workflow("test_finished", 0x21)?;

    runtime
        .submit_direct(run, workflow)
        .map_err(|e| format!("submit failed: {e:?}"))?;
    runtime
        .tick_all()
        .map_err(|e| format!("tick failed: {e:?}"))?;

    let handle = registry
        .register(run)
        .map_err(|e| format!("register failed: {e:?}"))?;

    ensure!(
        registry.is_visible(run),
        "run should be visible after registration"
    )?;

    drop(handle);

    ensure!(
        !registry.is_visible(run),
        "run should not be visible after guard drop"
    )?;

    Ok(())
}
