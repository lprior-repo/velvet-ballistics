#![forbid(unsafe_code)]

use crate::budget::{AggregateResourceBudget, AggregateResourceUsage};

fn zero_usage() -> AggregateResourceUsage {
    AggregateResourceUsage::default()
}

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
fn kani_budget_add_dim_zero() {
    let current: u64 = kani::any();
    let requested: u64 = kani::any();
    let sum = u128::from(current) + u128::from(requested);
    match crate::budget::add_dim(current, requested, "steps") {
        Ok(value) => assert_eq!(u128::from(value), sum),
        Err(crate::budget::AggregateBudgetError::Overflow { .. }) => {
            assert!(sum > u128::from(u64::MAX));
        }
        Err(_) => panic!("unexpected addition error"),
    }
}

#[kani::proof]
fn kani_budget_sub_dim_zero() {
    let current: u64 = kani::any();
    let requested: u64 = kani::any();
    match crate::budget::sub_dim(current, requested, "steps") {
        Ok(value) => assert_eq!(
            u128::from(value) + u128::from(requested),
            u128::from(current)
        ),
        Err(crate::budget::AggregateBudgetError::Underflow { .. }) => {
            assert!(requested > current);
        }
        Err(_) => panic!("unexpected subtraction error"),
    }
}

#[kani::proof]
fn kani_aggregate_usage_zero() {
    let usage = zero_usage();

    let budget = zero_budget();

    let result = usage.try_add_budget(&budget);
    assert!(matches!(result, Ok(value) if value.max_steps_executable == 0));
}

#[kani::proof]
fn kani_try_add_budget_zero_current() {
    let usage = zero_usage();

    let budget = AggregateResourceBudget {
        max_steps_executable: 1,
        ..zero_budget()
    };

    let result = usage.try_add_budget(&budget);
    assert!(matches!(result, Ok(value) if value.max_steps_executable == 1));
}
