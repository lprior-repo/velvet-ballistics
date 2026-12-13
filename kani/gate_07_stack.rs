
#![forbid(unsafe_code)]

use vb_core::ids::{SlotIdx, StepIdx};
use vb_core::value::ConstValue;
use vb_core::workflow::{ExprOp, ExprProgram, ResourceContract, WorkflowParts};
use vb_validate::gates::validate_gate_07_expression_stack_depth;

#[kani::proof]
fn kani_gate_07_depth_bounded() {
    let ops = vec![ExprOp::LoadSlot(SlotIdx::new(0))];
    let expr = ExprProgram {
        ops: ops.into_boxed_slice(),
        max_stack: 1,
    };

    let parts = WorkflowParts {
        name: Box::from("kani_g7"),
        digest: vb_core::ids::WorkflowDigest::from_bytes([0u8; 32]),
        nodes: Box::new([vb_core::workflow::CompiledNode {
            id: StepIdx::new(0),
            output: None,
            next: None,
            on_error: None,
            error_slot: None,
            kind: vb_core::workflow::CompiledNodeKind::Finish {
                result: SlotIdx::new(0),
            },
        }]),
        expressions: Box::new([expr]),
        accessors: Box::new([]),
        constants: Box::new([ConstValue::Null]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    };

    let result = validate_gate_07_expression_stack_depth(&parts);

    kani::assert(
        result.is_ok(),
        "expr with max_stack=1 should pass when contract allows it",
    );
}

#[kani::proof]
fn kani_gate_07_no_overflow() {
    let ops = vec![
        ExprOp::LoadSlot(SlotIdx::new(0)),
        ExprOp::LoadSlot(SlotIdx::new(0)),
        ExprOp::LoadSlot(SlotIdx::new(0)),
    ];
    let expr = ExprProgram {
        ops: ops.into_boxed_slice(),
        max_stack: 3,
    };

    let parts = WorkflowParts {
        name: Box::from("kani_g7_overflow"),
        digest: vb_core::ids::WorkflowDigest::from_bytes([0u8; 32]),
        nodes: Box::new([vb_core::workflow::CompiledNode {
            id: StepIdx::new(0),
            output: None,
            next: None,
            on_error: None,
            error_slot: None,
            kind: vb_core::workflow::CompiledNodeKind::Finish {
                result: SlotIdx::new(0),
            },
        }]),
        expressions: Box::new([expr]),
        accessors: Box::new([]),
        constants: Box::new([ConstValue::Null]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    };

    let _result = validate_gate_07_expression_stack_depth(&parts);
}
