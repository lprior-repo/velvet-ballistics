use crate::ValidationError;
use crate::gates::*;
use vb_core::ids::SlotIdx;
use vb_core::workflow::{ExprProgram, ResourceContract};

use crate::test_helpers::{finish_node, make_parts};

#[test]
fn accepts_empty_expressions() {
    let parts = make_parts(vec![finish_node(0, 0)], 1);
    assert_eq!(validate_gate_07_expression_stack_depth(&parts), Ok(()));
}

#[test]
fn accepts_valid_single_load_expression() {
    let mut parts = make_parts(vec![finish_node(0, 0)], 1);
    parts.expressions = Box::new([ExprProgram {
        ops: Box::new([ExprOp::LoadSlot(SlotIdx::new(0))]),
        max_stack: 1,
    }]);
    assert_eq!(validate_gate_07_expression_stack_depth(&parts), Ok(()));
}

#[test]
fn accepts_valid_load_and_binary_op() {
    let mut parts = make_parts(vec![finish_node(0, 0)], 2);
    parts.expressions = Box::new([ExprProgram {
        ops: Box::new([
            ExprOp::LoadSlot(SlotIdx::new(0)),
            ExprOp::LoadSlot(SlotIdx::new(1)),
            ExprOp::Eq,
        ]),
        max_stack: 2,
    }]);
    assert_eq!(validate_gate_07_expression_stack_depth(&parts), Ok(()));
}

#[test]
fn append_if_rejects_two_operands_even_when_peak_matches() {
    let mut parts = make_parts(vec![finish_node(0, 0)], 2);
    parts.expressions = Box::new([ExprProgram {
        ops: Box::new([
            ExprOp::LoadSlot(SlotIdx::new(0)),
            ExprOp::LoadSlot(SlotIdx::new(1)),
            ExprOp::AppendIf,
        ]),
        max_stack: 2,
    }]);
    assert_eq!(
        crate::gates::validate_gate_07_expression_stack_depth(&parts),
        Err(ValidationError::ExpressionStackExceeded {
            declared: 0,
            limit: 64,
        })
    );
}

#[test]
fn append_if_leaves_one_operand_for_the_next_reduction() {
    let mut parts = make_parts(vec![finish_node(0, 0)], 3);
    parts.expressions = Box::new([ExprProgram {
        ops: Box::new([
            ExprOp::LoadSlot(SlotIdx::new(0)),
            ExprOp::LoadSlot(SlotIdx::new(1)),
            ExprOp::LoadSlot(SlotIdx::new(2)),
            ExprOp::AppendIf,
            ExprOp::LoadSlot(SlotIdx::new(1)),
            ExprOp::LoadSlot(SlotIdx::new(2)),
            ExprOp::AppendIf,
        ]),
        max_stack: 3,
    }]);
    assert_eq!(
        crate::gates::validate_gate_07_expression_stack_depth(&parts),
        Ok(())
    );
}

#[test]
fn accepts_multiple_expressions() {
    let mut parts = make_parts(vec![finish_node(0, 0)], 2);
    parts.expressions = Box::new([
        ExprProgram {
            ops: Box::new([ExprOp::LoadSlot(SlotIdx::new(0))]),
            max_stack: 1,
        },
        ExprProgram {
            ops: Box::new([ExprOp::LoadSlot(SlotIdx::new(1))]),
            max_stack: 1,
        },
    ]);
    assert_eq!(validate_gate_07_expression_stack_depth(&parts), Ok(()));
}

#[test]
fn accepts_unary_op_after_load() {
    let mut parts = make_parts(vec![finish_node(0, 0)], 1);
    parts.expressions = Box::new([ExprProgram {
        ops: Box::new([ExprOp::LoadSlot(SlotIdx::new(0)), ExprOp::Not]),
        max_stack: 1,
    }]);
    assert_eq!(validate_gate_07_expression_stack_depth(&parts), Ok(()));
}

#[test]
fn rejects_stack_mismatch_declared_too_high() {
    let mut parts = make_parts(vec![finish_node(0, 0)], 1);
    parts.expressions = Box::new([ExprProgram {
        ops: Box::new([ExprOp::LoadSlot(SlotIdx::new(0))]),
        max_stack: 2,
    }]);
    assert!(matches!(
        validate_gate_07_expression_stack_depth(&parts),
        Err(ValidationError::ExpressionStackMismatch { .. })
    ));
}

#[test]
fn rejects_stack_mismatch_declared_too_low() {
    let mut parts = make_parts(vec![finish_node(0, 0)], 1);
    parts.expressions = Box::new([ExprProgram {
        ops: Box::new([ExprOp::LoadSlot(SlotIdx::new(0))]),
        max_stack: 0,
    }]);
    assert!(matches!(
        validate_gate_07_expression_stack_depth(&parts),
        Err(ValidationError::ExpressionStackMismatch { .. })
    ));
}

#[test]
fn rejects_expression_exceeding_contract() {
    let mut parts = make_parts(vec![finish_node(0, 0)], 1);
    parts.resource_contract = ResourceContract {
        max_expr_stack: 1,
        ..ResourceContract::DEFAULT
    };
    parts.expressions = Box::new([ExprProgram {
        ops: Box::new([
            ExprOp::LoadSlot(SlotIdx::new(0)),
            ExprOp::LoadSlot(SlotIdx::new(0)),
        ]),
        max_stack: 2,
    }]);
    assert!(matches!(
        validate_gate_07_expression_stack_depth(&parts),
        Err(ValidationError::ExpressionStackExceeded { .. })
    ));
}

#[test]
fn rejects_contract_exceeding_protocol_limit() {
    let mut parts = make_parts(vec![finish_node(0, 0)], 1);
    parts.resource_contract = ResourceContract {
        max_expr_stack: 128,
        ..ResourceContract::DEFAULT
    };
    assert!(matches!(
        validate_gate_07_expression_stack_depth(&parts),
        Err(ValidationError::ExpressionStackExceeded { .. })
    ));
}

#[test]
fn rejects_underflow_binary_op_on_empty_stack() {
    let mut parts = make_parts(vec![finish_node(0, 0)], 1);
    parts.expressions = Box::new([ExprProgram {
        ops: Box::new([ExprOp::Eq]),
        max_stack: 0,
    }]);
    assert!(matches!(
        validate_gate_07_expression_stack_depth(&parts),
        Err(ValidationError::ExpressionStackExceeded { .. })
    ));
}

#[test]
fn rejects_underflow_unary_op_on_empty_stack() {
    let mut parts = make_parts(vec![finish_node(0, 0)], 1);
    parts.expressions = Box::new([ExprProgram {
        ops: Box::new([ExprOp::Not]),
        max_stack: 0,
    }]);
    assert!(matches!(
        validate_gate_07_expression_stack_depth(&parts),
        Err(ValidationError::ExpressionStackExceeded { .. })
    ));
}

#[test]
fn compute_depth_empty() {
    assert_eq!(compute_stack_depth(&[]), Ok(0));
}

#[test]
fn compute_depth_single_load() {
    assert_eq!(
        compute_stack_depth(&[ExprOp::LoadSlot(SlotIdx::new(0))]),
        Ok(1)
    );
}

#[test]
fn compute_depth_load_and_binary() {
    assert_eq!(
        compute_stack_depth(&[
            ExprOp::LoadSlot(SlotIdx::new(0)),
            ExprOp::LoadSlot(SlotIdx::new(1)),
            ExprOp::Eq,
        ]),
        Ok(2)
    );
}

#[test]
fn compute_depth_three_loads_then_two_binary() {
    assert_eq!(
        compute_stack_depth(&[
            ExprOp::LoadSlot(SlotIdx::new(0)),
            ExprOp::LoadSlot(SlotIdx::new(1)),
            ExprOp::LoadSlot(SlotIdx::new(2)),
            ExprOp::Add,
            ExprOp::Eq,
        ]),
        Ok(3)
    );
}
