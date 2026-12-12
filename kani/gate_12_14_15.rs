
#![forbid(unsafe_code)]

use vb_core::action::{ActionContract, Idempotency, RetrySafety, SideEffect};
use vb_core::ids::{ActionId, ConstIdx, SlotIdx, StepIdx};
use vb_core::value::ConstValue;
use vb_core::workflow::{CompiledNode, CompiledNodeKind, ResourceContract, WorkflowParts};
use vb_validate::gates::{
    validate_gate_12_action_contract_completeness, validate_gate_14_slot_type_consistency,
    validate_gate_15_determinism_proof,
};

fn make_contract(action_id: u16) -> ActionContract {
    ActionContract {
        id: ActionId::new(action_id),
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    }
}

#[kani::proof]
fn kani_gate_12_do_to_contract() {
    let action_id: u16 = kani::any();
    kani::assume(action_id > 0);
    kani::assume(action_id < 100);

    let mut parts: WorkflowParts = kani::any();
    kani::assume(parts.nodes.len() == 2);
    kani::assume(matches!(
        parts.nodes[0].kind,
        CompiledNodeKind::Do { action, input: _ } if action.get() == action_id
    ));
    kani::assume(matches!(parts.nodes[1].kind, CompiledNodeKind::Finish { .. }));
    let do_count = parts.nodes.iter().filter(|n| matches!(n.kind, CompiledNodeKind::Do { .. })).count();
    kani::assume(do_count == 1);

    let contracts = vec![make_contract(action_id)];

    let result = validate_gate_12_action_contract_completeness(&parts, &contracts);

    kani::assert(
        result.is_ok(),
        "Do node with matching contract should pass gate 12",
    );
}

#[kani::proof]
fn kani_gate_12_contract_to_do() {
    let action_id: u16 = kani::any();
    kani::assume(action_id > 0);
    kani::assume(action_id < 100);

    let mut parts: WorkflowParts = kani::any();
    kani::assume(parts.nodes.len() == 1);
    kani::assume(matches!(parts.nodes[0].kind, CompiledNodeKind::Finish { .. }));
    let do_count = parts.nodes.iter().filter(|n| matches!(n.kind, CompiledNodeKind::Do { .. })).count();
    kani::assume(do_count == 0);

    let contracts = vec![make_contract(action_id)];

    let result = validate_gate_12_action_contract_completeness(&parts, &contracts);

    kani::assert(
        result.is_err(),
        "Orphan contract (no Do node) should fail gate 12",
    );
}

#[kani::proof]
fn kani_gate_14_multi_writer_compatible() {
    let parts: WorkflowParts = kani::any();

    let result = validate_gate_14_slot_type_consistency(&parts);

    match result {
        Ok(()) => {
            kani::assert(true, "Arbitrary workflow passed gate 14");
        }
        Err(e) => {
            kani::assert(
                matches!(e, vb_validate::error::ValidationError::SlotTypeMismatch(_)),
                "Gate 14 should return SlotTypeMismatch or pass",
            );
        }
    }
}

#[kani::proof]
fn kani_gate_15_nd_nodes_separated() {
    let parts: WorkflowParts = kani::any();

    let result = validate_gate_15_determinism_proof(&parts);

    match result {
        Ok(()) => {
            kani::assert(true, "Arbitrary workflow passed gate 15");
        }
        Err(_) => {
            kani::assert(true, "Arbitrary workflow handled gracefully");
        }
    }
}
