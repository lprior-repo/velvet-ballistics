//   - `count_and_push_loop_body`            <- crates/vb_core/src/budget/loop_body.rs:222-249
//     declared error-exit filter             <- crates/vb_core/src/budget/loop_region.rs:162-177
//   - `find_node_position`                  <- crates/vb_core/src/budget.rs:133-157
//   - `push_done_continuation`              <- crates/vb_core/src/budget/loop_body.rs:251-267
//   - `checked_step_add`                    <- crates/vb_core/src/budget/loop_body.rs:213-218
//   - `max_gather_pages`                    <- crates/vb_core/src/budget/reachable.rs:164-176
//   - `total`                               <- crates/vb_core/src/budget/loop_body.rs:42-46
//   - `count`                               <- crates/vb_core/src/budget/loop_region.rs:42-47
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

#[path = "production_inner/budget_computation_production.rs"]
pub mod production_inner;

//   - count_and_push_loop_body      (budget/loop_body.rs:222-249)
//   - find_node_position            (crates/vb_core/src/budget.rs:133-157)
//   - push_done_continuation        (budget/loop_body.rs:251-267)
//   - checked_step_add              (budget/loop_body.rs:213-218)
//   - collect_start_update_metrics  (budget/reachable.rs:164-176)
//   - count_total_steps_step_increment (budget/loop_body.rs:42-46)
//   - body_region_step_increment    (budget/loop_region.rs:42-47)
#[verifier::external]
fn prod_methods_drift_check() {
    // Reference every field of ResourceContract (crates/vb_core/src/workflow/resource_contract.rs:6-25)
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

    // crates/vb_core/src/workflow/node_kind.rs:12-153). CollectNext is referenced too, to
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

    // Reference every variant of BudgetTraversalError (budget/traversal_error.rs:8-16)
    // and BudgetError (budget/validate_error.rs:5-54) used by the spec.
    let _err = production_inner::BudgetTraversalError::StepCountOverflow { actual: 0 };
    let _err = production_inner::BudgetError::TotalStepsExceeded { actual: 0, limit: 0 };

    // mirror types so a rename in crates/vb_core/src/workflow/error.rs:11-91 breaks the build.
    // (crates/vb_core/src/workflow/node.rs:8-12) and both routing shapes of the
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
