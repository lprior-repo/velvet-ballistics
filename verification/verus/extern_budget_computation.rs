#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

#[path = "production_inner/budget_computation_production.rs"]
pub mod production_inner;

#[verifier::external]
fn prod_methods_drift_check() {
    let _contract = production_inner::ResourceContract {
        max_steps: 0,
        max_slots: 0,
        max_constants: 0,
        max_accessors: 0,
        max_expressions: 0,
        max_expr_stack: 0,
        max_step_budget_per_tick: 0,
        max_transitions_per_tick: 0,
        max_input_bytes: 0,
        max_output_bytes: 0,
        max_blob_bytes: 0,
        max_ipc_payload_bytes: 0,
        max_retry_attempts: 0,
        max_fanout: 0,
        max_collect_items: 0,
        max_queue_depth: 0,
        max_journal_batch_bytes: 0,
        allows_secret_results: false,
    };

    let entry = production_inner::StepIdx::new(0);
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
    let _kind = production_inner::CompiledNodeKind::CollectNext {
        collector_slot: slot,
        body: step,
        done: step,
    };
    let _kind = production_inner::CompiledNodeKind::RepeatStart {
        max_attempts: 0,
        body: step,
        done: step,
    };
    let constant = production_inner::ConstIdx::new(0);
    let reduce_slot = production_inner::SlotIdx::new(0);
    let _kind = production_inner::CompiledNodeKind::ReduceStart {
        limit: 65_535,
        input: reduce_slot,
        accumulator: reduce_slot,
        initial: constant,
        body: step,
        done: step,
    };

    let _err = production_inner::BudgetTraversalError::StepCountOverflow { actual: 0 };
    let _err = production_inner::BudgetError::TotalStepsExceeded { actual: 0, limit: 0 };

    let node_slot = production_inner::SlotIdx::new(0);
    let _node = production_inner::CompiledNode {
        retry: None,
        id: entry,
        output: production_inner::NodeOutput::Slot(node_slot),
        routing: production_inner::NodeRouting {
            next: production_inner::NodeContinuation::Step(step),
            error: production_inner::ErrorRouting::Handler {
                handler: step,
                error_slot: Some(node_slot),
            },
        },
        kind: production_inner::CompiledNodeKind::Nop,
    };
    let _node = production_inner::CompiledNode {
        retry: None,
        id: entry,
        output: production_inner::NodeOutput::Discard,
        routing: production_inner::NodeRouting {
            next: production_inner::NodeContinuation::End,
            error: production_inner::ErrorRouting::None,
        },
        kind: production_inner::CompiledNodeKind::Nop,
    };
    let _err = production_inner::workflow::WorkflowError::Other;

    let nodes: Vec<production_inner::CompiledNode> = Vec::new();
    let mut stack: Vec<production_inner::StepIdx> = Vec::new();
    let _ = production_inner::count_and_push_loop_body(
        0u64,
        0u64,
        0u64,
        &nodes,
        production_inner::StepIdx::new(0),
        production_inner::StepIdx::new(0),
        0,
        &mut stack,
    );
    let _ = production_inner::find_node_position(&nodes, production_inner::StepIdx::new(0), 0);
    let _ = production_inner::push_done_continuation(
        &nodes,
        production_inner::StepIdx::new(0),
        0,
        &mut stack,
    );
    let _ = production_inner::checked_step_add(0u64, 0u64);
    let _ = production_inner::collect_start_update_metrics(0u32, 0u32, 0u32, 0u32);
    let _ = production_inner::count_total_steps_step_increment(
        0u64,
        production_inner::StepIdx::new(0),
    );
    let _ = production_inner::body_region_step_increment(0u64);
}

}
pub use production_inner::*;
