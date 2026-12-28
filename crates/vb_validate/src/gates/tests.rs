#![forbid(unsafe_code)]

use crate::ValidationError;
use crate::gates::{
    validate_gate_09_slot_references, validate_gate_10_node_kind_specific,
    validate_gate_11_loop_body_graph,
};
use crate::test_helpers::{finish_node, make_parts};
use vb_core::ids::{BranchCount, ConstIdx, FanoutLimit, SlotIdx, StepIdx};
use vb_core::value::ConstValue;
use vb_core::workflow::{
    CompiledInputConstraint, CompiledInputSlot, CompiledNodeKind, InputSlotKind, node,
};

fn jump_node(index: u16, target: u16) -> vb_core::workflow::CompiledNode {
    node(
        StepIdx::new(index),
        CompiledNodeKind::Jump {
            target: StepIdx::new(target),
        },
        None,
        None,
    )
}

#[test]
fn gate_10_accepts_jump_with_valid_target() {
    let parts = make_parts(vec![jump_node(0, 1), finish_node(1, 0)], 1);
    assert_eq!(validate_gate_10_node_kind_specific(&parts), Ok(()));
}

#[test]
fn gate_10_rejects_jump_target_at_node_count() {
    let parts = make_parts(vec![jump_node(0, 1)], 1);
    assert_eq!(
        validate_gate_10_node_kind_specific(&parts),
        Err(ValidationError::NodeKindConstraintViolation {
            node_index: 0,
            detail: String::from("Jump target step 1 out of range (node_count 1)"),
        })
    );
}

#[test]
fn gate_10_rejects_jump_target_out_of_range() {
    let parts = make_parts(vec![jump_node(0, 99), finish_node(1, 0)], 1);
    assert_eq!(
        validate_gate_10_node_kind_specific(&parts),
        Err(ValidationError::NodeKindConstraintViolation {
            node_index: 0,
            detail: String::from("Jump target step 99 out of range (node_count 2)"),
        })
    );
}

#[test]
fn gate_11_accepts_jump_with_valid_target() {
    let parts = make_parts(vec![jump_node(0, 1), finish_node(1, 0)], 1);
    assert_eq!(validate_gate_11_loop_body_graph(&parts), Ok(()));
}

#[test]
fn gate_11_rejects_jump_target_at_node_count() {
    let parts = make_parts(vec![jump_node(0, 1)], 1);
    assert_eq!(
        validate_gate_11_loop_body_graph(&parts),
        Err(ValidationError::LoopBodyStepOutOfRange {
            step: 1,
            node_count: 1,
            source_node: 0,
            label: String::from("jump target"),
        })
    );
}

#[test]
fn gate_11_rejects_jump_target_out_of_range() {
    let parts = make_parts(vec![jump_node(0, 99), finish_node(1, 0)], 1);
    assert_eq!(
        validate_gate_11_loop_body_graph(&parts),
        Err(ValidationError::LoopBodyStepOutOfRange {
            step: 99,
            node_count: 2,
            source_node: 0,
            label: String::from("jump target"),
        })
    );
}

#[test]
fn gate_09_accepts_input_slot_in_range() {
    let mut parts = make_parts(vec![finish_node(0, 0)], 1);
    parts.input_slots = Box::new([CompiledInputSlot {
        slot: SlotIdx::new(0),
        kind: InputSlotKind::Any,
        constraint: CompiledInputConstraint::required(),
    }]);
    assert_eq!(validate_gate_09_slot_references(&parts), Ok(()));
}

#[test]
fn gate_09_rejects_input_slot_out_of_range() {
    let mut parts = make_parts(vec![finish_node(0, 0)], 1);
    parts.input_slots = Box::new([CompiledInputSlot {
        slot: SlotIdx::new(5),
        kind: InputSlotKind::Any,
        constraint: CompiledInputConstraint::required(),
    }]);
    assert_eq!(
        validate_gate_09_slot_references(&parts),
        Err(ValidationError::SlotReferenceOutOfRange {
            slot: 5,
            slot_count: 1,
            context: String::from("input_slot 0"),
        })
    );
}

#[test]
fn gate_09_rejects_concurrent_foreach_and_lane_end_slots_out_of_range() {
    let bad_foreach = node(
        StepIdx::new(0),
        CompiledNodeKind::ForEachConcurrentStart {
            input: SlotIdx::new(0),
            item_slot: SlotIdx::new(9),
            limit: FanoutLimit::new(2),
            at_once: BranchCount::new(1),
            body: StepIdx::new(1),
            join: StepIdx::new(2),
        },
        None,
        None,
    );
    let parts = make_parts(vec![bad_foreach], 2);
    assert_eq!(
        validate_gate_09_slot_references(&parts),
        Err(ValidationError::SlotReferenceOutOfRange {
            slot: 9,
            slot_count: 2,
            context: String::from("node 0"),
        })
    );

    let bad_lane_end = node(
        StepIdx::new(0),
        CompiledNodeKind::ConcurrentLaneEnd {
            owner: StepIdx::new(0),
            result: Some(SlotIdx::new(4)),
        },
        None,
        None,
    );
    let parts = make_parts(vec![bad_lane_end], 2);
    assert_eq!(
        validate_gate_09_slot_references(&parts),
        Err(ValidationError::SlotReferenceOutOfRange {
            slot: 4,
            slot_count: 2,
            context: String::from("node 0"),
        })
    );
}

#[test]
fn gate_10_validates_reduce_start_initial_const_bounds() {
    let reduce = node(
        StepIdx::new(0),
        CompiledNodeKind::ReduceStart {
            limit: 4,
            input: SlotIdx::new(0),
            accumulator: SlotIdx::new(1),
            initial: ConstIdx::new(0),
            body: StepIdx::new(1),
            done: StepIdx::new(2),
        },
        None,
        None,
    );
    let mut parts = make_parts(vec![reduce, finish_node(1, 0), finish_node(2, 1)], 2);
    assert_eq!(
        validate_gate_10_node_kind_specific(&parts),
        Err(ValidationError::NodeKindConstraintViolation {
            node_index: 0,
            detail: String::from("ReduceStart initial const index 0 out of range (const_count 0)"),
        })
    );

    parts.constants = Box::new([ConstValue::I64(0)]);
    assert_eq!(validate_gate_10_node_kind_specific(&parts), Ok(()));
}

#[test]
fn gate_14_maps_real_constant_writers() {
    use CompiledNodeKind as Kind;
    for second in [
        ConstValue::Bool(true),
        ConstValue::I64(i64::MIN),
        ConstValue::I64(0),
        ConstValue::I64(i64::MAX),
    ] {
        let compatible = matches!(second, ConstValue::Bool(_));
        let mut parts = make_parts(Vec::new(), 1);

        parts.constants = Box::new([ConstValue::Bool(false), second]);
        parts.nodes = Box::new([
            node(
                StepIdx::ZERO,
                Kind::SetConst {
                    value: ConstIdx::new(0),
                },
                Some(SlotIdx::ZERO),
                Some(StepIdx::new(1)),
            ),
            node(
                StepIdx::new(1),
                Kind::SetConst {
                    value: ConstIdx::new(1),
                },
                Some(SlotIdx::ZERO),
                Some(StepIdx::new(2)),
            ),
            node(
                StepIdx::new(2),
                Kind::Finish {
                    result: SlotIdx::ZERO,
                },
                None,
                None,
            ),
        ]);
        let result = super::validate_gate_14_slot_type_consistency(&parts);
        if compatible {
            assert!(result.is_ok());
        } else {
            assert_eq!(
                result,
                Err(ValidationError::SlotTypeInconsistency { slot: 0 })
            );
        }
    }
}
