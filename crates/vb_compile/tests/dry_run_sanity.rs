use dry_run_core::{
    workflow::{
        ErrorRouting, NodeContinuation, NodeOutput, NodeRouting, ResourceContract,
        SecretResultPolicy,
    },
    ActionId, CompiledNode, CompiledNodeKind, StepIdx,
};
use vb_core as dry_run_core;

fn make_nop_node() -> CompiledNode {
    CompiledNode {
        id: StepIdx::ZERO,
        output: NodeOutput::Discard,
        routing: NodeRouting {
            next: NodeContinuation::End,
            error: ErrorRouting::None,
        },
        kind: CompiledNodeKind::Nop,
        retry: None,
    }
}

#[test]
fn dry_run_nop_node_constructs() {
    let node = make_nop_node();
    assert_eq!(node.id, StepIdx::ZERO);
}

#[test]
fn dry_run_resource_contract_constructs() {
    let contract = ResourceContract {
        max_steps: 1,
        max_slots: 1,
        max_constants: 0,
        max_accessors: 0,
        max_expressions: 0,
        max_expr_stack: 1,
        max_step_budget_per_tick: 1,
        max_transitions_per_tick: 1,
        max_input_bytes: 0,
        max_output_bytes: 0,
        max_blob_bytes: 0,
        max_ipc_payload_bytes: 0,
        max_retry_attempts: 0,
        max_fanout: 1,
        max_collect_items: 0,
        max_queue_depth: 1,
        max_journal_batch_bytes: 0,
        allows_secret_results: SecretResultPolicy::Deny,
    };
    assert_eq!(contract.max_steps, 1);
    assert!(!contract.allows_secret_results.allows());
}

#[test]
fn dry_run_action_id_newtype() {
    let id = ActionId::new(42);
    assert_eq!(id.get(), 42);
}
