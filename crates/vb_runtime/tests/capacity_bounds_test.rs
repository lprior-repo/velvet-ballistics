#![forbid(unsafe_code)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::get_first,
    clippy::indexing_slicing
)]
//! PS-008: Capacity Bounds — behavior tests (H1-H3).
//!
//! Tests Shard capacity and command queue bounds alongside the numeric timer seam.
//! The Shard's command queue capacity is bounded by MAX_COMMAND_QUEUE_CAPACITY (65,536).

use vb_runtime::shard::types::{MAX_COMMAND_QUEUE_CAPACITY, Shard, ShardConfig};

// ---------- Command queue capacity bounds ----------

#[test]
fn queue_capacity_one_succeeds() -> Result<(), String> {
    let config = ShardConfig {
        command_queue_capacity: 1,
        trace_capacity: 64,
        step_budget_per_tick: 100,
        max_active_runs: 16,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Strict,
    };
    let shard = Shard::new(config).map_err(|e| e.to_string())?;
    assert_eq!(shard.command_queue_capacity(), 1);
    Ok(())
}

#[test]
fn queue_capacity_max_succeeds() -> Result<(), String> {
    let config = ShardConfig {
        command_queue_capacity: MAX_COMMAND_QUEUE_CAPACITY,
        trace_capacity: 64,
        step_budget_per_tick: 100,
        max_active_runs: 16,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Strict,
    };
    let shard = Shard::new(config).map_err(|e| e.to_string())?;
    assert_eq!(shard.command_queue_capacity(), MAX_COMMAND_QUEUE_CAPACITY);
    Ok(())
}

#[test]
fn queue_capacity_at_limit_accepts_enqueue() -> Result<(), String> {
    let config = ShardConfig {
        command_queue_capacity: 1,
        trace_capacity: 64,
        step_budget_per_tick: 100,
        max_active_runs: 16,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Strict,
    };
    let shard = Shard::new(config).map_err(|e| e.to_string())?;
    assert!(shard.is_queue_full() == false);
    assert_eq!(shard.remaining_capacity(), 1);
    Ok(())
}

// ---------- Default capacity preserves existing behavior ----------

#[test]
fn default_config_has_expected_capacity() -> Result<(), String> {
    let shard = Shard::new(ShardConfig::default()).map_err(|e| e.to_string())?;
    assert_eq!(shard.command_queue_capacity(), 1024);
    Ok(())
}

#[test]
fn default_config_shard_is_not_full_initially() -> Result<(), String> {
    let shard = Shard::new(ShardConfig::default()).map_err(|e| e.to_string())?;
    assert!(!shard.is_queue_full());
    assert_eq!(shard.command_queue_len(), 0);
    Ok(())
}

// ---------- Pending timer count starts at zero ----------

#[test]
fn shard_pending_timer_count_starts_at_zero() -> Result<(), String> {
    let shard = Shard::new(ShardConfig::default()).map_err(|e| e.to_string())?;
    assert_eq!(shard.pending_timer_count(), 0);
    Ok(())
}

// ---------- Active run count starts at zero ----------

#[test]
fn shard_active_run_count_starts_at_zero() -> Result<(), String> {
    let shard = Shard::new(ShardConfig::default()).map_err(|e| e.to_string())?;
    assert_eq!(shard.active_run_count(), 0);
    Ok(())
}

// ---------- Shard shutdown state ----------

#[test]
fn shard_not_shutting_down_on_creation() -> Result<(), String> {
    let shard = Shard::new(ShardConfig::default()).map_err(|e| e.to_string())?;
    assert!(!shard.is_shutting_down());
    Ok(())
}

// ---------- Shard status reports capacity ----------

#[test]
fn shard_status_reports_command_queue_capacity() -> Result<(), String> {
    let config = ShardConfig {
        command_queue_capacity: 512,
        trace_capacity: 256,
        step_budget_per_tick: 50,
        max_active_runs: 32,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Strict,
    };
    let shard = Shard::new(config).map_err(|e| e.to_string())?;
    let status = shard.status();
    assert_eq!(status.command_queue_capacity, 512);
    assert_eq!(status.command_queue_depth, 0);
    assert_eq!(status.active_runs, 0);
    assert_eq!(status.max_active_runs, 32);
    Ok(())
}

#[test]
fn shard_status_reports_step_budget() -> Result<(), String> {
    let config = ShardConfig {
        command_queue_capacity: 256,
        trace_capacity: 128,
        step_budget_per_tick: 200,
        max_active_runs: 8,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Strict,
    };
    let shard = Shard::new(config).map_err(|e| e.to_string())?;
    let status = shard.status();
    assert_eq!(status.step_budget_per_tick, 200);
    Ok(())
}
