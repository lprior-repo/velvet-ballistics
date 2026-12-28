#![forbid(unsafe_code)]

use crate::budget::{AggregateResourceBudget, AggregateResourceUsage};

fn zero_budget() -> AggregateResourceBudget {
    AggregateResourceBudget {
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
        max_result_bytes: 0,
        max_total_slots_written: 0,
        max_timer_entries: 0,
        max_trace_events: 0,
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

#[kani::proof]
fn kani_budget_add_one_plus_zero() {
    assert!(matches!(crate::budget::add_dim(1u64, 0u64, "steps"), Ok(v) if v == 1));
}

#[kani::proof]
fn kani_budget_add_zero_plus_one() {
    assert!(matches!(crate::budget::add_dim(0u64, 1u64, "steps"), Ok(v) if v == 1));
}

#[kani::proof]
fn kani_budget_sub_one_minus_one() {
    assert!(matches!(crate::budget::sub_dim(1u64, 1u64, "steps"), Ok(v) if v == 0));
}

#[kani::proof]
fn kani_budget_sub_one_minus_zero() {
    assert!(matches!(crate::budget::sub_dim(1u64, 0u64, "steps"), Ok(v) if v == 1));
}

#[kani::proof]
fn kani_budget_add_one_plus_one() {
    assert!(matches!(crate::budget::add_dim(1u64, 1u64, "steps"), Ok(v) if v == 2));
}

#[kani::proof]
// The error label is exactly 5 bytes. Allow one further memcmp exit check.
#[kani::unwind(6)]
fn kani_budget_add_one_plus_max_overflow() {
    assert!(matches!(
        crate::budget::add_dim(1u64, u64::MAX, "steps"),
        Err(crate::budget::AggregateBudgetError::Overflow { resource: "steps" })
    ));
}

#[kani::proof]
// The error label is exactly 5 bytes. Allow one further memcmp exit check.
#[kani::unwind(6)]
fn kani_budget_sub_one_minus_two_underflow() {
    assert!(matches!(
        crate::budget::sub_dim(1u64, 2u64, "steps"),
        Err(crate::budget::AggregateBudgetError::Underflow { resource: "steps" })
    ));
}

#[kani::proof]
fn kani_aggregate_usage_one_step() {
    let usage = AggregateResourceUsage {
        max_steps_executable: 1,
        ..AggregateResourceUsage::default()
    };

    let budget = AggregateResourceBudget {
        max_steps_executable: 1,
        ..zero_budget()
    };

    let result = usage.try_add_budget(&budget);
    assert!(matches!(result, Ok(next) if next.max_steps_executable == 2));
}
