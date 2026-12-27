#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::budget::{
    AggregateResourceBudget, AggregateResourceCapacity, AggregateResourceUsage, BoundednessPolicy,
    BudgetError, WholeWorkflowBudget,
};
use crate::engine::signals::StepBudget;

#[path = "kani_workflow_budget_generators.rs"]
mod budget_generators;

impl kani::Arbitrary for AggregateResourceUsage {
    fn any() -> Self {
        Self {
            max_steps_executable: kani::any(),
            max_action_tickets: kani::any(),
            max_parallel_in_flight: kani::any(),
            max_gather_pages: kani::any(),
            max_gather_items: kani::any(),
            max_result_bytes: kani::any(),
            max_total_slots_written: kani::any(),
            max_timer_entries: kani::any(),
            max_trace_events: kani::any(),
            max_active_runs: kani::any(),
            max_queue_depth: kani::any(),
            max_journal_batch_bytes: kani::any(),
            max_ipc_payload_bytes: kani::any(),
            max_blob_bytes: kani::any(),
            max_input_bytes: kani::any(),
            max_step_budget_per_tick: kani::any(),
            max_transitions_per_tick: kani::any(),
            max_open_gates: kani::any(),
            max_signal_subscriptions: kani::any(),
            max_incident_emissions: kani::any(),
            max_transitions: kani::any(),
            max_journal_bytes_total: kani::any(),
            max_value_store_entries: kani::any(),
            max_cost_units: kani::any(),
        }
    }
}

impl kani::Arbitrary for AggregateResourceBudget {
    fn any() -> Self {
        Self {
            max_steps_executable: kani::any(),
            max_action_tickets: kani::any(),
            max_parallel_in_flight: kani::any(),
            max_retries_per_action: kani::any(),
            max_gather_pages: kani::any(),
            max_gather_items: kani::any(),
            max_for_each_iterations: kani::any(),
            max_together_branches: kani::any(),
            max_repeat_attempts: kani::any(),
            max_run_time_seconds: kani::any(),
            max_result_bytes: kani::any(),
            max_total_slots_written: kani::any(),
            max_timer_entries: kani::any(),
            max_trace_events: kani::any(),
            max_queue_depth: kani::any(),
            max_journal_batch_bytes: kani::any(),
            max_ipc_payload_bytes: kani::any(),
            max_blob_bytes: kani::any(),
            max_input_bytes: kani::any(),
            max_step_budget_per_tick: kani::any(),
            max_transitions_per_tick: kani::any(),
            max_open_gates: kani::any(),
            max_signal_subscriptions: kani::any(),
            max_incident_emissions: kani::any(),
            max_transitions: kani::any(),
            max_journal_bytes_total: kani::any(),
            max_value_store_entries: kani::any(),
            max_cost_units: kani::any(),
        }
    }
}

impl kani::Arbitrary for AggregateResourceCapacity {
    fn any() -> Self {
        Self {
            max_steps_executable: kani::any(),
            max_action_tickets: kani::any(),
            max_parallel_in_flight: kani::any(),
            max_gather_pages: kani::any(),
            max_gather_items: kani::any(),
            max_result_bytes: kani::any(),
            max_total_slots_written: kani::any(),
            max_timer_entries: kani::any(),
            max_trace_events: kani::any(),
            max_active_runs: kani::any(),
            max_queue_depth: kani::any(),
            max_journal_batch_bytes: kani::any(),
            max_ipc_payload_bytes: kani::any(),
            max_blob_bytes: kani::any(),
            max_input_bytes: kani::any(),
            max_step_budget_per_tick: kani::any(),
            max_transitions_per_tick: kani::any(),
            max_open_gates: kani::any(),
            max_signal_subscriptions: kani::any(),
            max_incident_emissions: kani::any(),
            max_transitions: kani::any(),
            max_journal_bytes_total: kani::any(),
            max_value_store_entries: kani::any(),
            max_cost_units: kani::any(),
            tenant_quota_cost_units: kani::any(),
            global_quota_cost_units: kani::any(),
        }
    }
}

impl kani::Arbitrary for StepBudget {
    fn any() -> Self {
        StepBudget::new(kani::any())
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn kani_harness_boundedness_policy_validate() {
    let policy = BoundednessPolicy::DEFAULT;
    let budget = WholeWorkflowBudget {
        max_total_steps: kani::any(),
        max_total_slots: kani::any(),
        max_fanout: kani::any(),
        max_nesting_depth: kani::any(),
        max_steps_executable: kani::any(),
        max_action_tickets: kani::any(),
        max_parallel_in_flight: kani::any(),
        max_retries_per_action: kani::any(),
        max_gather_pages: kani::any(),
        max_gather_items: kani::any(),
        max_for_each_iterations: kani::any(),
        max_together_branches: kani::any(),
        max_repeat_attempts: kani::any(),
        max_run_time_seconds: kani::any(),
        max_result_bytes: kani::any(),
        max_total_slots_written: kani::any(),
        max_timer_entries: kani::any(),
        max_trace_events: kani::any(),
        max_journal_batch_bytes: kani::any(),
        max_queue_depth: kani::any(),
        max_ipc_payload_bytes: kani::any(),
        max_blob_bytes: kani::any(),
        max_input_bytes: kani::any(),
        max_open_gates: kani::any(),
        max_signal_subscriptions: kani::any(),
        max_incident_emissions: kani::any(),
        max_transitions: kani::any(),
        max_journal_bytes_total: kani::any(),
        max_value_store_entries: kani::any(),
        max_cost_units: kani::any(),
    };
    let result = policy.validate(&budget);
    match result {
        Ok(()) => {
            kani::assert(
                budget.max_total_steps <= policy.max_total_steps,
                "max_total_steps within policy bound",
            );
            kani::assert(
                budget.max_total_slots <= policy.max_total_slots,
                "max_total_slots within policy bound",
            );
        }
        Err(e) => {
            kani::cover!(
                matches!(e, BudgetError::TotalStepsExceeded { .. }),
                "TotalStepsExceeded variant reached"
            );
            kani::cover!(
                matches!(e, BudgetError::TotalSlotsExceeded { .. }),
                "TotalSlotsExceeded variant reached"
            );
            kani::cover!(
                matches!(e, BudgetError::FanoutExceeded { .. }),
                "FanoutExceeded variant reached"
            );
            kani::cover!(
                matches!(e, BudgetError::NestingDepthExceeded { .. }),
                "NestingDepthExceeded variant reached"
            );
            kani::cover!(
                matches!(e, BudgetError::ParallelExceeded { .. }),
                "ParallelExceeded variant reached"
            );
            kani::cover!(
                matches!(e, BudgetError::ActionTicketsExceeded { .. }),
                "ActionTicketsExceeded variant reached"
            );
            kani::cover!(
                matches!(e, BudgetError::RunTimeExceeded { .. }),
                "RunTimeExceeded variant reached"
            );
            kani::cover!(
                matches!(e, BudgetError::ResultBytesExceeded { .. }),
                "ResultBytesExceeded variant reached"
            );
            kani::cover!(
                matches!(e, BudgetError::StepsExecutableExceeded { .. }),
                "StepsExecutableExceeded variant reached"
            );
        }
    }
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_harness_try_add_budget_no_overflow() {
    let usage: AggregateResourceUsage = kani::any();
    let budget: AggregateResourceBudget = kani::any();
    let result = usage.try_add_budget(&budget);
    let expected = usage
        .max_steps_executable
        .checked_add(u64::from(budget.max_steps_executable));
    if let Ok(total) = &result {
        assert_eq!(Some(total.max_steps_executable), expected);
    }
    if expected.is_none() {
        assert!(result.is_err());
    }
    kani::cover!(result.is_ok(), "try_add_budget returns Ok");
    kani::cover!(result.is_err(), "try_add_budget returns Err");
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_harness_fits_within_exact() {
    let usage: AggregateResourceUsage = kani::any();
    let capacity: AggregateResourceCapacity = kani::any();
    let result = usage.fits_within(&capacity);
    match result {
        Ok(()) => {
            kani::assert(
                usage.max_steps_executable <= capacity.max_steps_executable,
                "steps_executable within capacity",
            );
        }
        Err(_) => {
            kani::cover!(
                usage.max_steps_executable > capacity.max_steps_executable,
                "steps_executable exceeds capacity"
            );
        }
    }
}

#[kani::proof]
#[kani::unwind(6)]
fn kani_harness_step_budget_consume() {
    let mut budget: StepBudget = kani::any();
    let before = budget.remaining();
    let result = budget.try_take();
    match result {
        Ok(true) => {
            kani::assert(
                budget.remaining() == before.saturating_sub(1),
                "remaining decremented correctly",
            );
        }
        Ok(false) => {
            kani::assert(
                before == 0,
                "try_take returns false only when budget is exhausted",
            );
        }
        Err(_) => {
            kani::assert(
                before > crate::limits::MAX_STEP_BUDGET,
                "invariant violation: remaining exceeds hard ceiling",
            );
        }
    }
    kani::cover!(result.is_ok(), "try_take returns Ok");
    kani::cover!(result.is_err(), "try_take returns Err");
}
