use crate::gates::*;
use vb_core::action::{ActionContract, ActionName, Idempotency, RetrySafety, SideEffect};
use vb_core::ids::{ActionId, ConstIdx, SlotIdx, StepIdx};
use vb_core::value::ConstValue;
use vb_core::workflow::CompiledNode;

use crate::ValidationError;
use crate::gates::{
    validate_gate_12_action_contract_completeness, validate_gate_14_slot_type_consistency,
    validate_gate_15_determinism_proof,
};

use crate::test_helpers::{finish_node, make_parts, nop_node};

fn do_node(index: u16, action: u16, input: u16) -> CompiledNode {
    vb_core::workflow::node(
        StepIdx::new(index),
        CompiledNodeKind::Do {
            action: ActionId::new(action),
            input: SlotIdx::new(input),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(index.saturating_add(1))),
    )
}

fn make_contract(action_id: u16) -> ActionContract {
    let name = ActionName::from_static_infallible("test-action");
    assert_eq!(ActionName::new("test-action"), Ok(name.clone()));
    ActionContract {
        id: ActionId::new(action_id),
        name,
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

fn set_const_node(index: u16, const_idx: u16, output_slot: u16) -> CompiledNode {
    vb_core::workflow::node(
        StepIdx::new(index),
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(const_idx),
        },
        Some(SlotIdx::new(output_slot)),
        Some(StepIdx::new(index.saturating_add(1))),
    )
}

#[test]
fn gate_12_accepts_no_do_nodes_no_contracts() {
    let parts = make_parts(vec![finish_node(0, 0)], 1);
    assert_eq!(
        validate_gate_12_action_contract_completeness(&parts, &[]),
        Ok(())
    );
}

#[test]
fn gate_12_accepts_do_node_with_matching_contract() {
    let parts = make_parts(vec![do_node(0, 1, 0), finish_node(1, 0)], 1);
    let contracts = [make_contract(1)];
    assert_eq!(
        validate_gate_12_action_contract_completeness(&parts, &contracts),
        Ok(())
    );
}

#[test]
fn gate_12_accepts_multiple_do_nodes_with_contracts() {
    let parts = make_parts(
        vec![do_node(0, 1, 0), do_node(1, 2, 0), finish_node(2, 0)],
        1,
    );
    let contracts = [make_contract(1), make_contract(2)];
    assert_eq!(
        validate_gate_12_action_contract_completeness(&parts, &contracts),
        Ok(())
    );
}

#[test]
fn gate_12_rejects_missing_contract() {
    let parts = make_parts(vec![do_node(0, 5, 0), finish_node(1, 0)], 1);
    assert!(matches!(
        validate_gate_12_action_contract_completeness(&parts, &[]),
        Err(ValidationError::ActionContractMissing { .. })
    ));
}

#[test]
fn gate_12_rejects_orphan_contract() {
    let parts = make_parts(vec![finish_node(0, 0)], 1);
    let contracts = [make_contract(99)];
    assert!(matches!(
        validate_gate_12_action_contract_completeness(&parts, &contracts),
        Err(ValidationError::ActionContractOrphan { .. })
    ));
}

#[test]
fn gate_12_rejects_partial_mismatch() {
    let parts = make_parts(vec![do_node(0, 1, 0), finish_node(1, 0)], 1);
    let contracts = [make_contract(1), make_contract(2)];
    assert!(matches!(
        validate_gate_12_action_contract_completeness(&parts, &contracts),
        Err(ValidationError::ActionContractOrphan { .. })
    ));
}

#[test]
fn gate_12_accepts_two_do_nodes_one_contract() {
    let parts = make_parts(
        vec![do_node(0, 1, 0), do_node(1, 1, 0), finish_node(2, 0)],
        1,
    );
    let contracts = [make_contract(1)];
    assert_eq!(
        validate_gate_12_action_contract_completeness(&parts, &contracts),
        Ok(())
    );
}

#[test]
fn gate_14_accepts_empty_slots() {
    let mut terminal = nop_node(0);
    terminal.routing.next = None.into();
    let parts = make_parts(vec![terminal], 0);
    assert_eq!(validate_gate_14_slot_type_consistency(&parts), Ok(()));
}

#[test]
fn gate_14_accepts_consistent_types() {
    let mut parts = make_parts(
        vec![
            set_const_node(0, 0, 0),
            set_const_node(1, 1, 0),
            finish_node(2, 0),
        ],
        1,
    );
    parts.constants = Box::new([ConstValue::I64(1), ConstValue::I64(2)]);
    assert_eq!(validate_gate_14_slot_type_consistency(&parts), Ok(()));
}

#[test]
fn gate_14_rejects_inconsistent_types() {
    let mut parts = make_parts(
        vec![
            set_const_node(0, 0, 0),
            set_const_node(1, 1, 0),
            finish_node(2, 0),
        ],
        1,
    );
    parts.constants = Box::new([ConstValue::I64(1), ConstValue::Bool(true)]);
    assert!(matches!(
        validate_gate_14_slot_type_consistency(&parts),
        Err(ValidationError::SlotTypeInconsistency { .. })
    ));
}

#[test]
fn gate_14_accepts_single_set_const() {
    let mut terminal = set_const_node(0, 0, 0);
    terminal.routing.next = None.into();
    let mut parts = make_parts(vec![terminal], 1);
    parts.constants = Box::new([ConstValue::I64(42)]);
    assert_eq!(validate_gate_14_slot_type_consistency(&parts), Ok(()));
}

#[test]
fn gate_14_accepts_different_slots_with_different_types() {
    let mut parts = make_parts(
        vec![
            set_const_node(0, 0, 0),
            set_const_node(1, 1, 1),
            finish_node(2, 0),
        ],
        2,
    );
    parts.constants = Box::new([ConstValue::I64(1), ConstValue::Bool(false)]);
    assert_eq!(validate_gate_14_slot_type_consistency(&parts), Ok(()));
}

#[test]
fn gate_15_accepts_deterministic_workflow() {
    let parts = make_parts(vec![finish_node(0, 0)], 1);
    assert_eq!(validate_gate_15_determinism_proof(&parts), Ok(()));
}

#[test]
fn gate_15_accepts_do_followed_by_deterministic() {
    let parts = make_parts(vec![do_node(0, 1, 0), finish_node(1, 0)], 1);
    assert_eq!(validate_gate_15_determinism_proof(&parts), Ok(()));
}

#[test]
fn gate_15_accepts_adjacent_do_nodes() {
    let parts = make_parts(
        vec![do_node(0, 1, 0), do_node(1, 2, 0), finish_node(2, 0)],
        1,
    );
    assert_eq!(validate_gate_15_determinism_proof(&parts), Ok(()));
}

#[test]
fn gate_15_accepts_ask_followed_by_do() {
    let ask_node = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::Ask {
            prompt: SlotIdx::new(0),
            timeout_slot: None.into(),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(1)),
    );
    let parts = make_parts(vec![ask_node, do_node(1, 1, 0), finish_node(2, 0)], 1);
    assert_eq!(validate_gate_15_determinism_proof(&parts), Ok(()));
}

#[test]
fn gate_15_accepts_do_with_no_next() {
    let node = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::Do {
            action: ActionId::new(1),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        None,
    );
    let parts = make_parts(vec![node], 1);
    assert_eq!(validate_gate_15_determinism_proof(&parts), Ok(()));
}

#[test]
fn gate_15_accepts_nop_workflow() {
    let parts = make_parts(vec![nop_node(0)], 0);
    assert_eq!(validate_gate_15_determinism_proof(&parts), Ok(()));
}

#[test]
fn gate_15_accepts_do_nop_do_sequence() {
    let parts = make_parts(
        vec![
            do_node(0, 1, 0),
            nop_node(1),
            do_node(2, 2, 0),
            finish_node(3, 0),
        ],
        1,
    );
    assert_eq!(validate_gate_15_determinism_proof(&parts), Ok(()));
}

#[test]
fn gate_12_reports_the_first_repeated_pair_through_contract_validation() {
    use vb_core::capability::Capability;
    let parts = make_parts(vec![do_node(0, 7, 0), finish_node(1, 0)], 1);
    for (names, first_index, duplicate_index, expected_name) in [
        (["a", "a", "b"], 0, 1, "a"),
        (["a", "b", "a"], 0, 2, "a"),
        (["a", "b", "b"], 1, 2, "b"),
        (["a", "a", "a"], 0, 1, "a"),
    ] {
        let mut contract = make_contract(7);
        contract.required_capabilities =
            Box::new(names.map(|s| Capability::new(Box::from(s), contract.id)));
        assert_eq!(
            validate_gate_12_action_contract_completeness(&parts, &[contract]),
            Err(ValidationError::CapabilityDuplicate {
                action_id: 7,
                first_index,
                duplicate_index,
                name: expected_name.to_owned(),
            })
        );
    }
}
