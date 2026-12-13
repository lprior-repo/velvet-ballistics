//   - `WholeWorkflowBudget`                  <- crates/vb_core/src/budget/compute.rs:15-47
//   - `WholeWorkflowBudget::compute`         <- crates/vb_core/src/budget/compute.rs:52-56
//   - `BoundednessPolicy`                    <- crates/vb_core/src/budget/validate.rs:6-30
//   - `BoundednessPolicy::validate`          <- crates/vb_core/src/budget/validate.rs:59-118
//   - `BudgetError`                          <- crates/vb_core/src/budget/validate_error.rs:7-54
//   - `AggregateResourceBudget`              <- crates/vb_core/src/budget/aggregate.rs:10-38
//   - `AggregateResourceUsage`               <- crates/vb_core/src/budget/aggregate.rs:72-96
//   - `AggregateBudgetError`                 <- crates/vb_core/src/budget/aggregate.rs:156-188
//   - `validate_aggregate_budget`            <- crates/vb_core/src/budget/aggregate_validate.rs:108-242
//   - `validate_step_ceilings`               <- crates/vb_core/src/budget.rs:22-50
//   - `add_dim`, `sub_dim`                   <- crates/vb_core/src/budget.rs:52-70
//   - `count_total_steps`                    <- crates/vb_core/src/budget/loop_body.rs:11-17
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

#[path = "production_inner/budget_bounded_production.rs"]
pub mod production_inner;

#[verifier::external]
fn prod_methods_drift_check(
    entry: production_inner::StepIdx,
    contract: production_inner::ResourceContract,
) {
    // constant at budget/validate.rs:33-57).
    let policy = production_inner::BoundednessPolicy::DEFAULT;

    // rename in budget/compute.rs:15-47.
    let budget = production_inner::WholeWorkflowBudget {
        max_total_steps: 0,
        max_total_slots: 0,
        max_fanout: 0,
        max_nesting_depth: 0,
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
        max_journal_batch_bytes: 0,
        max_queue_depth: 0,
        max_ipc_payload_bytes: 0,
        max_blob_bytes: 0,
        max_input_bytes: 0,
        max_open_gates: 0,
        max_signal_subscriptions: 0,
        max_incident_emissions: 0,
        max_transitions: 0,
        max_journal_bytes_total: 0,
        max_value_store_entries: 0,
        max_cost_units: 0,
    };

    // rename in budget/aggregate.rs:10-38.
    let arb = production_inner::AggregateResourceBudget {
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
    };

    // production field set (budget/aggregate.rs:72-96).
    let aru = production_inner::AggregateResourceUsage::default();

    // any rename in budget/aggregate.rs:42-68.
    let cap = production_inner::AggregateResourceCapacity {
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
        tenant_quota_cost_units: 0,
        global_quota_cost_units: 0,
    };

    // crates/vb_core/src/workflow/node_kind.rs:12-153). Constructing them with the
    let step = production_inner::StepIdx::new(0);
    let slot = production_inner::SlotIdx::new(0);
    let _kind = production_inner::CompiledNodeKind::ForEachStart {
        input: slot,
        item_slot: slot,
        limit: 0,
        body: step,
        done: step,
    };
    let _kind = production_inner::CompiledNodeKind::CollectStart {
        source: slot,
        limit: 0,
        page_size: 0,
        body: step,
        done: step,
    };

    let nodes: &[production_inner::workflow::CompiledNode] = &[];
    let _ = production_inner::whole_workflow_budget_compute(nodes, entry, &contract);
    let _ = production_inner::WholeWorkflowBudget::compute(nodes, entry, &contract);
    let _ = production_inner::boundedness_policy_validate(&policy, &budget);
    let _ = policy.validate(&budget);
    let _ = production_inner::validate_aggregate_budget(&arb, &policy);
    let _ = production_inner::validate_step_ceilings(&arb);
    let _ = production_inner::aggregate_resource_usage_try_add_budget(&aru, &arb);
    let _ = production_inner::aggregate_resource_usage_try_subtract_budget(&aru, &arb);
    let _ = production_inner::aggregate_resource_usage_fits_within(&aru, &cap);
    let _ = production_inner::aggregate_resource_usage_check_policy(&aru, &policy);
    let _ = production_inner::add_dim(0u64, 0u64, "");
    let _ = production_inner::sub_dim(0u64, 0u64, "");

    // (crates/vb_core/src/workflow/node.rs:8-12) so a field drift breaks the build.
    let node_step = production_inner::StepIdx::new(0);
    let node_slot = production_inner::SlotIdx::new(0);
    let _node = production_inner::workflow::CompiledNode {
        retry: None,
        id: node_step,
        output: production_inner::workflow::NodeOutput::Slot(node_slot),
        routing: production_inner::workflow::NodeRouting {
            next: production_inner::workflow::NodeContinuation::Step(node_step),
            error: production_inner::workflow::ErrorRouting::Handler {
                handler: node_step,
                error_slot: Some(node_slot),
            },
        },
        kind: production_inner::CompiledNodeKind::Nop,
    };
    let _node = production_inner::workflow::CompiledNode {
        retry: None,
        id: node_step,
        output: production_inner::workflow::NodeOutput::Discard,
        routing: production_inner::workflow::NodeRouting {
            next: production_inner::workflow::NodeContinuation::End,
            error: production_inner::workflow::ErrorRouting::None,
        },
        kind: production_inner::CompiledNodeKind::Nop,
    };
}

}
pub use production_inner::*;
