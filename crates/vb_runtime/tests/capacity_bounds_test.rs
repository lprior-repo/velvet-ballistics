#![forbid(unsafe_code)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::get_first,
    clippy::indexing_slicing
)]

use vb_runtime::shard::types::{MAX_COMMAND_QUEUE_CAPACITY, Shard, ShardConfig};

#[test]
fn queue_capacity_one_succeeds() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 1,
        trace_capacity: 64,
        step_budget_per_tick: 100,
        max_active_runs: 16,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Strict,
    };
    let shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.command_queue_capacity(), 1);
    Ok(())
}

#[test]
fn queue_capacity_max_succeeds() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: MAX_COMMAND_QUEUE_CAPACITY,
        trace_capacity: 64,
        step_budget_per_tick: 100,
        max_active_runs: 16,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Strict,
    };
    let shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.command_queue_capacity(), MAX_COMMAND_QUEUE_CAPACITY);
    Ok(())
}

#[test]
fn queue_capacity_at_limit_accepts_enqueue() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 1,
        trace_capacity: 64,
        step_budget_per_tick: 100,
        max_active_runs: 16,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Strict,
    };
    let shard = Shard::new(config)?;
    proptest::prop_assert!(!shard.is_queue_full());
    proptest::prop_assert_eq!(shard.remaining_capacity(), 1);
    Ok(())
}

#[test]
fn default_config_has_expected_capacity() -> proptest::test_runner::TestCaseResult {
    let shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.command_queue_capacity(), 1024);
    Ok(())
}

#[test]
fn default_config_shard_is_not_full_initially() -> proptest::test_runner::TestCaseResult {
    let shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert!(!shard.is_queue_full());
    proptest::prop_assert_eq!(shard.command_queue_len(), 0);
    Ok(())
}

#[test]
fn shard_pending_timer_count_starts_at_zero() -> proptest::test_runner::TestCaseResult {
    let shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    Ok(())
}

#[test]
fn shard_active_run_count_starts_at_zero() -> proptest::test_runner::TestCaseResult {
    let shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    Ok(())
}

#[test]
fn shard_not_shutting_down_on_creation() -> proptest::test_runner::TestCaseResult {
    let shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert!(!shard.is_shutting_down());
    Ok(())
}

#[test]
fn shard_status_reports_command_queue_capacity() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 512,
        trace_capacity: 256,
        step_budget_per_tick: 50,
        max_active_runs: 32,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Strict,
    };
    let shard = Shard::new(config)?;
    let status = shard.status();
    proptest::prop_assert_eq!(status.command_queue_capacity, 512);
    proptest::prop_assert_eq!(status.command_queue_depth, 0);
    proptest::prop_assert_eq!(status.active_runs, 0);
    proptest::prop_assert_eq!(status.max_active_runs, 32);
    Ok(())
}

#[test]
fn shard_status_reports_step_budget() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 256,
        trace_capacity: 128,
        step_budget_per_tick: 200,
        max_active_runs: 8,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Strict,
    };
    let shard = Shard::new(config)?;
    let status = shard.status();
    proptest::prop_assert_eq!(status.step_budget_per_tick, 200);
    Ok(())
}
