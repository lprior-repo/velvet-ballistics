//   - `WholeWorkflowBudget`        <- crates/vb_core/src/budget/compute.rs:15-47
//   - `WholeWorkflowBudget::compute` <- crates/vb_core/src/budget/compute.rs:52-56
//   - `BudgetTraversalError`       <- crates/vb_core/src/budget/traversal_error.rs:9-16
//   - `WorkflowError`              <- crates/vb_core/src/workflow/error.rs:11-103
//   - `ResourceContract`           <- crates/vb_core/src/workflow/resource_contract.rs:6-25
//   - `CompiledNode`               <- crates/vb_core/src/workflow/node.rs:8-14
//   - `CompiledNodeKind`           <- crates/vb_core/src/workflow/node_kind.rs:12-153
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

#[path = "production_inner/budget_monotonic_production.rs"]
pub mod production_inner;

#[verifier::external]
fn prod_methods_drift_check(
    entry: production_inner::StepIdx,
    contract: production_inner::ResourceContract,
) {
    // Reference every field of WholeWorkflowBudget (budget/compute.rs:15-47)
    let _budget = production_inner::WholeWorkflowBudget {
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

    // Reference BudgetTraversalError variants (budget/traversal_error.rs:9-16).
    let step = production_inner::StepIdx::new(0);
    let _err = production_inner::BudgetTraversalError::EntryOutOfBounds { entry };
    let _err = production_inner::BudgetTraversalError::StepOutOfBounds { step };
    let _err = production_inner::BudgetTraversalError::StepCountOverflow { actual: 0 };
    let _err = production_inner::BudgetTraversalError::DepthOverflow { depth: 0 };
    let _err = production_inner::BudgetTraversalError::JumpCycle { step, target: step };

    // mirror aligns with production (crates/vb_core/src/workflow/node_kind.rs:12-153).
    let slot = production_inner::SlotIdx::new(0);
    let constant = production_inner::ConstIdx::new(0);
    let _kind = production_inner::workflow::CompiledNodeKind::TogetherBranch {
        branch: 0,
        entry: step,
        join: step,
        accumulator: slot,
    };
    let _kind = production_inner::workflow::CompiledNodeKind::TogetherJoin {
        branch_count: 0,
        accumulator: slot,
    };
    let _kind = production_inner::workflow::CompiledNodeKind::CollectStart {
        source: slot,
        limit: 0,
        page_size: 0,
        body: step,
        done: step,
    };
    let _kind = production_inner::workflow::CompiledNodeKind::CollectPage {
        collector_slot: slot,
        body: step,
        done: step,
    };
    let _kind = production_inner::workflow::CompiledNodeKind::CollectNext {
        collector_slot: slot,
        body: step,
        done: step,
    };
    let _kind = production_inner::workflow::CompiledNodeKind::CollectFinish {
        collector_slot: slot,
    };
    let _kind = production_inner::workflow::CompiledNodeKind::ReduceStart {
        limit: 65_535,
        input: slot,
        accumulator: slot,
        initial: constant,
        body: step,
        done: step,
    };
    let _kind = production_inner::workflow::CompiledNodeKind::ReduceNext {
        iterator_slot: slot,
        accumulator: slot,
        body: step,
        done: step,
    };
    let _kind = production_inner::workflow::CompiledNodeKind::ReduceFinish { accumulator: slot };
    let _kind = production_inner::workflow::CompiledNodeKind::RepeatAttempt {
        attempt_slot: slot,
        body: step,
        done: step,
    };
    let _kind = production_inner::workflow::CompiledNodeKind::RepeatCheck {
        attempt_slot: slot,
        done: step,
    };
    let _kind = production_inner::workflow::CompiledNodeKind::RepeatFinish { result: slot };
    let _kind = production_inner::workflow::CompiledNodeKind::RetryCheck {
        policy_slot: slot,
        body: step,
        exhausted: step,
    };
    let _kind = production_inner::workflow::CompiledNodeKind::ErrorHandler {
        body: step,
        handler: step,
        error_slot: None,
    };
    let _kind = production_inner::workflow::CompiledNodeKind::WaitUntil { deadline_slot: slot };
    let _kind = production_inner::workflow::CompiledNodeKind::WaitEvent {
        event: slot,
        timeout_slot: None,
    };
    let _kind = production_inner::workflow::CompiledNodeKind::Ask {
        prompt: slot,
        timeout_slot: None,
    };
    let _kind = production_inner::workflow::CompiledNodeKind::AskResume { answer: slot };
    let _kind = production_inner::workflow::CompiledNodeKind::Finish { result: slot };

    let nodes: &[production_inner::workflow::CompiledNode] = &[];
    let _ = production_inner::whole_workflow_budget_compute(nodes, entry, &contract);
    let _ = production_inner::WholeWorkflowBudget::compute(nodes, entry, &contract);

    // (crates/vb_core/src/workflow/node.rs:8-14) so a field drift breaks the build.
    let node_slot = production_inner::SlotIdx::new(0);
    let _node = production_inner::workflow::CompiledNode {
        retry: None,
        id: step,
        output: production_inner::workflow::NodeOutput::Slot(node_slot),
        routing: production_inner::workflow::NodeRouting {
            next: production_inner::workflow::NodeContinuation::Step(step),
            error: production_inner::workflow::ErrorRouting::Handler {
                handler: step,
                error_slot: Some(node_slot),
            },
        },
        kind: production_inner::workflow::CompiledNodeKind::Nop,
    };
    let _node = production_inner::workflow::CompiledNode {
        retry: None,
        id: step,
        output: production_inner::workflow::NodeOutput::Discard,
        routing: production_inner::workflow::NodeRouting {
            next: production_inner::workflow::NodeContinuation::End,
            error: production_inner::workflow::ErrorRouting::None,
        },
        kind: production_inner::workflow::CompiledNodeKind::Nop,
    };
}

}
pub use production_inner::*;
