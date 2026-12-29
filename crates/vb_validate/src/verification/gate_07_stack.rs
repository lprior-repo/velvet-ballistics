#![forbid(unsafe_code)]

use super::kani_gate_08_accessor::workflow_parts_with_accessors;
use crate::{
    ValidationError,
    gates::{compute_stack_depth, validate_gate_07_expression_stack_depth},
};
use vb_core::workflow::{ExprOp, ExprProgram};

#[kani::proof]
fn kani_gate_07_depth_bounded() {
    // A single load has depth one. Symbolic limits exercise both the
    // contract ceiling and the per-expression comparison.
    let mut parts = workflow_parts_with_accessors(Box::new([]), 1, 0);
    let limit = parts.resource_contract.max_expr_stack;
    parts.expressions = Box::new([ExprProgram {
        ops: Box::new([ExprOp::LoadSlot(kani::any())]),
        max_stack: 1,
    }]);
    let result = validate_gate_07_expression_stack_depth(&parts);
    if (1..=64).contains(&limit) {
        assert!(result.is_ok());
    } else {
        let expected = if limit == 0 {
            (1, 0)
        } else {
            (usize::from(limit), 64)
        };
        assert!(matches!(
            result,
            Err(ValidationError::ExpressionStackExceeded { declared, limit })
                if (declared, limit) == expected
        ));
    }
    std::mem::forget(parts);
}

#[kani::proof]
// Three loads plus the terminating iterator check.
#[kani::unwind(4)]
fn kani_gate_07_no_overflow() {
    let load = || ExprOp::LoadSlot(kani::any());
    assert_eq!(compute_stack_depth(&[load(), load(), load()]), Ok(3));
    // Treating AppendIf as binary would silently accept a missing operand.
    assert!(matches!(
        compute_stack_depth(&[load(), load(), ExprOp::AppendIf]),
        Err(ValidationError::ExpressionStackExceeded {
            declared: 0,
            limit: 64
        })
    ));
    // An operator with two operands must not wrap the depth at zero or one.
    assert!(matches!(
        compute_stack_depth(&[load(), ExprOp::Eq]),
        Err(ValidationError::ExpressionStackExceeded {
            declared: 0,
            limit: 64
        })
    ));
}
