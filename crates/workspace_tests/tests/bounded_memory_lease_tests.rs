#![cfg(test)]
#![forbid(unsafe_code)]

use std::error::Error;
use vb_core::budget::{AggregateResourceBudget, AggregateResourceCapacity, AggregateResourceUsage};

fn small_budget() -> AggregateResourceBudget {
    AggregateResourceBudget {
        max_steps_executable: 10,
        max_action_tickets: 5,
        max_parallel_in_flight: 2,
        max_retries_per_action: 3,
        max_gather_pages: 1,
        max_gather_items: 100,
        max_for_each_iterations: 50,
        max_together_branches: 4,
        max_repeat_attempts: 3,
        max_run_time_seconds: 60,
        max_result_bytes: 1024,
        max_total_slots_written: 256,
        max_timer_entries: 100,
        max_trace_events: 1000,
        max_queue_depth: 32,
        max_journal_batch_bytes: 4096,
        max_ipc_payload_bytes: 8192,
        max_blob_bytes: 16384,
        max_input_bytes: 1024,
        max_step_budget_per_tick: 4,
        max_transitions_per_tick: 4,
        max_open_gates: 0,
        max_signal_subscriptions: 0,
        max_incident_emissions: 0,
        max_transitions: 0,
        max_journal_bytes_total: 0,
        max_value_store_entries: 0,
        max_cost_units: 0,
    }
}

#[allow(dead_code)]
fn small_capacity() -> AggregateResourceCapacity {
    AggregateResourceCapacity {
        max_steps_executable: 10,
        max_action_tickets: 5,
        max_parallel_in_flight: 2,
        max_gather_pages: 1,
        max_gather_items: 100,
        max_result_bytes: 1024,
        max_total_slots_written: 256,
        max_timer_entries: 100,
        max_trace_events: 1000,
        max_active_runs: 4,
        max_queue_depth: 32,
        max_journal_batch_bytes: 4096,
        max_ipc_payload_bytes: 8192,
        max_blob_bytes: 16384,
        max_input_bytes: 1024,
        max_step_budget_per_tick: 4,
        max_transitions_per_tick: 4,
        max_open_gates: u64::MAX,
        max_signal_subscriptions: u64::MAX,
        max_incident_emissions: u64::MAX,
        max_transitions: u64::MAX,
        max_journal_bytes_total: u64::MAX,
        max_value_store_entries: u64::MAX,
        max_cost_units: u64::MAX,
        tenant_quota_cost_units: u64::MAX,
        global_quota_cost_units: u64::MAX,
    }
}

fn tight_capacity() -> AggregateResourceCapacity {
    AggregateResourceCapacity {
        max_steps_executable: 5,
        max_action_tickets: 3,
        max_parallel_in_flight: 1,
        max_gather_pages: 1,
        max_gather_items: 50,
        max_result_bytes: 512,
        max_total_slots_written: 128,
        max_timer_entries: 50,
        max_trace_events: 500,
        max_active_runs: 2,
        max_queue_depth: 16,
        max_journal_batch_bytes: 2048,
        max_ipc_payload_bytes: 4096,
        max_blob_bytes: 8192,
        max_input_bytes: 512,
        max_step_budget_per_tick: 2,
        max_transitions_per_tick: 2,
        max_open_gates: u64::MAX,
        max_signal_subscriptions: u64::MAX,
        max_incident_emissions: u64::MAX,
        max_transitions: u64::MAX,
        max_journal_bytes_total: u64::MAX,
        max_value_store_entries: u64::MAX,
        max_cost_units: u64::MAX,
        tenant_quota_cost_units: u64::MAX,
        global_quota_cost_units: u64::MAX,
    }
}

fn headroom_capacity() -> AggregateResourceCapacity {
    AggregateResourceCapacity {
        max_steps_executable: 100,
        max_action_tickets: 50,
        max_parallel_in_flight: 20,
        max_gather_pages: 10,
        max_gather_items: 1000,
        max_result_bytes: 10240,
        max_total_slots_written: 2560,
        max_timer_entries: 1000,
        max_trace_events: 10000,
        max_active_runs: 40,
        max_queue_depth: 320,
        max_journal_batch_bytes: 40960,
        max_ipc_payload_bytes: 81920,
        max_blob_bytes: 163840,
        max_input_bytes: 10240,
        max_step_budget_per_tick: 40,
        max_transitions_per_tick: 40,
        max_open_gates: u64::MAX,
        max_signal_subscriptions: u64::MAX,
        max_incident_emissions: u64::MAX,
        max_transitions: u64::MAX,
        max_journal_bytes_total: u64::MAX,
        max_value_store_entries: u64::MAX,
        max_cost_units: u64::MAX,
        tenant_quota_cost_units: u64::MAX,
        global_quota_cost_units: u64::MAX,
    }
}

fn budget_with_bytes(result_bytes: u32, blob_bytes: u64) -> AggregateResourceBudget {
    AggregateResourceBudget {
        max_result_bytes: result_bytes,
        max_blob_bytes: blob_bytes,
        max_steps_executable: 0,
        max_action_tickets: 0,
        max_parallel_in_flight: 0,
        max_retries_per_action: 0,
        max_gather_pages: 0,
        max_gather_items: 0,
        max_for_each_iterations: 0,
        max_together_branches: 0,
        max_repeat_attempts: 0,
        max_run_time_seconds: 0,
        max_total_slots_written: 0,
        max_timer_entries: 0,
        max_trace_events: 0,
        max_queue_depth: 0,
        max_journal_batch_bytes: 0,
        max_ipc_payload_bytes: 0,
        max_input_bytes: 0,
        max_step_budget_per_tick: 0,
        max_transitions_per_tick: 0,
        max_open_gates: 0,
        max_signal_subscriptions: 0,
        max_incident_emissions: 0,
        max_transitions: 0,
        max_journal_bytes_total: 0,
        max_value_store_entries: 0,
        max_cost_units: 0,
    }
}

fn empty_usage() -> AggregateResourceUsage {
    AggregateResourceUsage {
        max_steps_executable: 0,
        max_action_tickets: 0,
        max_parallel_in_flight: 0,
        max_gather_pages: 0,
        max_gather_items: 0,
        max_result_bytes: 0,
        max_total_slots_written: 0,
        max_timer_entries: 0,
        max_trace_events: 0,
        max_active_runs: 0,
        max_queue_depth: 0,
        max_journal_batch_bytes: 0,
        max_ipc_payload_bytes: 0,
        max_blob_bytes: 0,
        max_input_bytes: 0,
        max_step_budget_per_tick: 0,
        max_transitions_per_tick: 0,
        max_open_gates: 0,
        max_signal_subscriptions: 0,
        max_incident_emissions: 0,
        max_transitions: 0,
        max_journal_bytes_total: 0,
        max_value_store_entries: 0,
        max_cost_units: 0,
    }
}

#[test]
fn reserve_then_drop_returns_memory_to_budget() -> Result<(), Box<dyn Error>> {
    let capacity = headroom_capacity();
    let initial_usage = empty_usage();

    initial_usage.fits_within(&capacity)?;

    let reserve_bytes: u64 = 256;
    let _run_id = vb_core::ids::RunId::new(1);

    let after_reserve = initial_usage.try_add_budget(&budget_with_bytes(
        u32::try_from(reserve_bytes)?,
        reserve_bytes,
    ))?;

    if after_reserve.max_result_bytes != reserve_bytes {
        return Err(format!(
            "reserve must increase result_bytes usage: expected {}, got {}",
            reserve_bytes, after_reserve.max_result_bytes
        )
        .into());
    }
    if after_reserve.max_blob_bytes != reserve_bytes {
        return Err(format!(
            "reserve must increase blob_bytes usage: expected {}, got {}",
            reserve_bytes, after_reserve.max_blob_bytes
        )
        .into());
    }

    let after_drop = after_reserve.try_subtract_budget(&budget_with_bytes(
        u32::try_from(reserve_bytes)?,
        reserve_bytes,
    ))?;

    if after_drop.max_result_bytes != 0 {
        return Err(format!(
            "after drop, result_bytes usage must return to 0: got {}",
            after_drop.max_result_bytes
        )
        .into());
    }
    if after_drop.max_blob_bytes != 0 {
        return Err(format!(
            "after drop, blob_bytes usage must return to 0: got {}",
            after_drop.max_blob_bytes
        )
        .into());
    }

    after_drop.fits_within(&capacity)?;

    Ok(())
}

#[test]
fn reserve_above_capacity_returns_capacity_exceeded() -> Result<(), Box<dyn Error>> {
    let budget = small_budget();
    let capacity = tight_capacity();
    let usage = empty_usage();

    usage.fits_within(&capacity)?;

    let result = usage.try_add_budget(&budget);
    if result.is_err() {
        return Err(format!(
            "try_add_budget must succeed for arithmetic (overflow check only): {:?}",
            result
        )
        .into());
    }

    let after_add = result?;

    let capacity_result = after_add.fits_within(&capacity);

    if !capacity_result.is_err() {
        return Err("resulting usage must exceed tight capacity".into());
    }

    let Err(error) = capacity_result else {
        return Err("expected CapacityExceeded error".into());
    };

    if !matches!(
        error,
        vb_core::budget::AggregateBudgetError::CapacityExceeded { .. }
    ) {
        return Err(format!(
            "Expected CapacityExceeded error for capacity exceeded case, got {:?}",
            error
        )
        .into());
    }

    Ok(())
}

#[test]
fn zero_size_reserve_follows_noop_contract() -> Result<(), Box<dyn Error>> {
    let usage = empty_usage();
    let capacity = headroom_capacity();

    let zero_budget = budget_with_bytes(0, 0);

    let result = usage.try_add_budget(&zero_budget);

    if result.is_err() {
        return Err("adding zero budget must be a no-op and return Ok".into());
    }

    let after = result?;

    if after.max_result_bytes != 0 {
        return Err(format!(
            "zero add must not change result_bytes: got {}",
            after.max_result_bytes
        )
        .into());
    }
    if after.max_blob_bytes != 0 {
        return Err(format!(
            "zero add must not change blob_bytes: got {}",
            after.max_blob_bytes
        )
        .into());
    }

    after.fits_within(&capacity)?;

    Ok(())
}

#[test]
fn no_panic_api_required_for_memory_operations() -> Result<(), Box<dyn Error>> {
    let usage = empty_usage();
    let capacity = headroom_capacity();

    let add_result = usage.try_add_budget(&small_budget());
    if add_result.is_err() {
        return Err("try_add_budget must not panic on valid input".into());
    }

    if let Ok(added) = add_result {
        let sub_result = added.try_subtract_budget(&small_budget());
        if sub_result.is_err() {
            return Err("try_subtract_budget must not panic on valid input".into());
        }
    }

    let fit_result = usage.fits_within(&capacity);
    if fit_result.is_err() {
        return Err("fits_within must not panic".into());
    }

    let policy_result = usage.check_policy(&vb_core::budget::BoundednessPolicy::DEFAULT);
    if policy_result.is_err() {
        return Err("check_policy must not panic".into());
    }

    let validate_result = vb_core::budget::validate_aggregate_budget(
        &small_budget(),
        &vb_core::budget::BoundednessPolicy::DEFAULT,
    );
    if validate_result.is_err() {
        return Err("validate_aggregate_budget must not panic".into());
    }

    Ok(())
}

#[test]
fn budget_accounting_exact_after_orphaned_lease_drop() -> Result<(), Box<dyn Error>> {
    let usage = empty_usage();
    let budget = budget_with_bytes(256, 0);

    let with_usage = usage.try_add_budget(&budget)?;

    if with_usage.max_result_bytes != 256 {
        return Err(format!(
            "after add, usage must be exactly 256: got {}",
            with_usage.max_result_bytes
        )
        .into());
    }

    let after_orphan = with_usage.try_subtract_budget(&budget)?;

    if after_orphan.max_result_bytes != 0 {
        return Err(format!(
            "after orphan drop, usage must return to exactly 0: got {}",
            after_orphan.max_result_bytes
        )
        .into());
    }

    let double_drop = after_orphan.try_subtract_budget(&budget);
    if !double_drop.is_err() {
        return Err("dropping already-dropped usage must fail with underflow error".into());
    }

    let Err(error) = double_drop else {
        return Err("double drop must produce error".into());
    };
    if !matches!(
        error,
        vb_core::budget::AggregateBudgetError::Underflow { .. }
    ) {
        return Err(format!("double drop must produce Underflow error, got: {:?}", error).into());
    }

    Ok(())
}

#[test]
fn reserve_overflow_returns_error() -> Result<(), Box<dyn Error>> {
    let max_usage = AggregateResourceUsage {
        max_result_bytes: u64::MAX,
        max_blob_bytes: u64::MAX,
        ..Default::default()
    };

    let budget = budget_with_bytes(1, 1);

    let result = max_usage.try_add_budget(&budget);

    if !result.is_err() {
        return Err("adding to max usage must return error, not panic".into());
    }

    let Err(error) = result else {
        return Err("overflow must produce error".into());
    };
    if !matches!(
        error,
        vb_core::budget::AggregateBudgetError::Overflow { .. }
    ) {
        return Err(format!("overflow must produce Overflow error, got: {:?}", error).into());
    }

    Ok(())
}

#[test]
fn release_underflow_returns_error() -> Result<(), Box<dyn Error>> {
    let usage = empty_usage();

    let budget = budget_with_bytes(1, 0);

    let result = usage.try_subtract_budget(&budget);

    if !result.is_err() {
        return Err("subtracting from zero must return error, not panic".into());
    }

    let Err(error) = result else {
        return Err("underflow must produce error".into());
    };
    if !matches!(
        error,
        vb_core::budget::AggregateBudgetError::Underflow { .. }
    ) {
        return Err(format!("underflow must produce Underflow error, got: {:?}", error).into());
    }

    Ok(())
}
