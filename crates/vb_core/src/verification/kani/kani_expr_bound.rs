#![forbid(unsafe_code)]

use crate::errors::CoreError;
use crate::ids::SlotIdx;
use crate::limits::{MAX_EXPRESSION_OPS, MAX_EXPRESSION_STACK};
use crate::workflow::{ExprOp, check_expr_stack_bound};

// At most 0 iterations in the longest loop, plus its exit check.
#[kani::proof]
#[kani::unwind(1)]
fn harness_empty_ops_rejects_missing_result() {
    let ops: [ExprOp; 0] = [];
    let result = check_expr_stack_bound(&ops, MAX_EXPRESSION_STACK);
    // validate_expr_final_depth requires one result, even for an empty program.
    assert!(matches!(result, Err(CoreError::ExpressionStackUnderflow)));
}

// At most 1 iterations in the longest loop, plus its exit check.
#[kani::proof]
#[kani::unwind(2)]
fn harness_single_loadslot_returns_one() {
    let ops = [ExprOp::LoadSlot(SlotIdx::new(0))];
    let result = check_expr_stack_bound(&ops, MAX_EXPRESSION_STACK);
    kani::assert(result.is_ok(), "single LoadSlot should return Ok");
    kani::assert(
        matches!(result, Ok(1)),
        "single LoadSlot should require stack of 1",
    );
}

// At most 1 iterations in the longest loop, plus its exit check.
#[kani::proof]
#[kani::unwind(2)]
fn harness_single_loadconst_returns_one() {
    use crate::ids::ConstIdx;
    let ops = [ExprOp::LoadConst(ConstIdx::new(0))];
    let result = check_expr_stack_bound(&ops, MAX_EXPRESSION_STACK);
    kani::assert(result.is_ok(), "single LoadConst should return Ok");
    kani::assert(
        matches!(result, Ok(1)),
        "single LoadConst should require stack of 1",
    );
}

// At most 1 iterations in the longest loop, plus its exit check.
#[kani::proof]
#[kani::unwind(2)]
fn harness_single_loadaccessor_returns_one() {
    use crate::ids::AccessorIdx;
    let ops = [ExprOp::LoadAccessor(AccessorIdx::new(0))];
    let result = check_expr_stack_bound(&ops, MAX_EXPRESSION_STACK);
    kani::assert(result.is_ok(), "single LoadAccessor should return Ok");
    kani::assert(
        matches!(result, Ok(1)),
        "single LoadAccessor should require stack of 1",
    );
}

// At most 3 iterations in the longest loop, plus its exit check.
#[kani::proof]
#[kani::unwind(4)]
fn harness_binary_op_tracks_depth_correctly() {
    let ops = [
        ExprOp::LoadSlot(SlotIdx::new(0)),
        ExprOp::LoadSlot(SlotIdx::new(1)),
        ExprOp::Add,
    ];
    let result = check_expr_stack_bound(&ops, MAX_EXPRESSION_STACK);
    kani::assert(result.is_ok(), "binary op sequence should return Ok");
    kani::assert(
        matches!(result, Ok(2)),
        "Add consumes 2, pushes 1, max depth is 2",
    );
}

// At most 2 iterations in the longest loop, plus its exit check.
#[kani::proof]
#[kani::unwind(3)]
fn harness_unary_op_tracks_depth_correctly() {
    let ops = [ExprOp::LoadSlot(SlotIdx::new(0)), ExprOp::Not];
    let result = check_expr_stack_bound(&ops, MAX_EXPRESSION_STACK);
    kani::assert(result.is_ok(), "unary op sequence should return Ok");
    kani::assert(
        matches!(result, Ok(1)),
        "Not consumes 1, pushes 1, max depth is 1",
    );
}

// At most 4 iterations in the longest loop, plus its exit check.
#[kani::proof]
#[kani::unwind(5)]
fn harness_appendif_tracks_depth_correctly() {
    let ops = [
        ExprOp::LoadSlot(SlotIdx::new(0)),
        ExprOp::LoadSlot(SlotIdx::new(1)),
        ExprOp::LoadSlot(SlotIdx::new(2)),
        ExprOp::AppendIf,
    ];
    let result = check_expr_stack_bound(&ops, MAX_EXPRESSION_STACK);
    kani::assert(result.is_ok(), "AppendIf sequence should return Ok");
    kani::assert(
        matches!(result, Ok(3)),
        "AppendIf consumes 3, pushes 1, max depth is 3",
    );
}

// At most 5 iterations in the longest loop, plus its exit check.
#[kani::proof]
#[kani::unwind(6)]
fn harness_nested_binary_ops_tracks_max_depth() {
    let ops = [
        ExprOp::LoadSlot(SlotIdx::new(0)),
        ExprOp::LoadSlot(SlotIdx::new(1)),
        ExprOp::LoadSlot(SlotIdx::new(2)),
        ExprOp::Add,
        ExprOp::Add,
    ];
    let result = check_expr_stack_bound(&ops, MAX_EXPRESSION_STACK);
    kani::assert(result.is_ok(), "nested binary ops should return Ok");
    kani::assert(matches!(result, Ok(3)), "max depth after nested Add is 3");
}

// At most 7 iterations in the longest loop, plus its exit check.
#[kani::proof]
#[kani::unwind(8)]
fn harness_all_unary_ops_valid() {
    let unary_ops = [
        ExprOp::Not,
        ExprOp::Exists,
        ExprOp::Length,
        ExprOp::Empty,
        ExprOp::Sum,
        ExprOp::Count,
        ExprOp::Unique,
    ];
    for op in unary_ops {
        let ops = [ExprOp::LoadSlot(SlotIdx::new(0)), op];
        let result = check_expr_stack_bound(&ops, MAX_EXPRESSION_STACK);
        kani::assert(result.is_ok(), "unary op should be valid");
        kani::assert(
            matches!(result, Ok(1)),
            "unary op should require stack of 1",
        );
    }
}

// A symbolic index ranges over all 20 operators. Production traverses
// two loads and the selected operator, followed by the loop exit.
#[kani::proof]
#[kani::unwind(4)]
fn harness_all_binary_ops_valid() {
    let binary_ops = [
        ExprOp::Eq,
        ExprOp::NotEq,
        ExprOp::Gt,
        ExprOp::Gte,
        ExprOp::Lt,
        ExprOp::Lte,
        ExprOp::And,
        ExprOp::Or,
        ExprOp::Add,
        ExprOp::Sub,
        ExprOp::Mul,
        ExprOp::Div,
        ExprOp::Contains,
        ExprOp::StartsWith,
        ExprOp::EndsWith,
        ExprOp::Has,
        ExprOp::Append,
        ExprOp::Merge,
        ExprOp::EuclidDiv,
        ExprOp::EuclidRem,
    ];
    let op = binary_ops[kani::any::<usize>() % binary_ops.len()];
    let ops = [
        ExprOp::LoadSlot(SlotIdx::new(0)),
        ExprOp::LoadSlot(SlotIdx::new(1)),
        op,
    ];
    let result = check_expr_stack_bound(&ops, MAX_EXPRESSION_STACK);
    kani::assert(result.is_ok(), "binary op should be valid");
    kani::assert(
        matches!(result, Ok(2)),
        "binary op should require stack of 2",
    );
}

// At most 3 iterations in the longest loop, plus its exit check.
#[kani::proof]
#[kani::unwind(4)]
fn harness_no_overflow_within_capacity() {
    for op in [
        ExprOp::LoadSlot(SlotIdx::new(0)),
        ExprOp::LoadConst(crate::ids::ConstIdx::new(0)),
        ExprOp::LoadAccessor(crate::ids::AccessorIdx::new(0)),
    ] {
        let result = check_expr_stack_bound(&[op], MAX_EXPRESSION_STACK);
        kani::assert(result.is_ok(), "load op should be ok within capacity");
    }
}

// At most 2 iterations in the longest loop, plus its exit check.
#[kani::proof]
#[kani::unwind(3)]
fn harness_checked_sub_underflow_detection() {
    let ops = [ExprOp::Not, ExprOp::LoadSlot(SlotIdx::new(0))];
    let result = check_expr_stack_bound(&ops, MAX_EXPRESSION_STACK);
    assert!(matches!(result, Err(CoreError::ExpressionStackUnderflow)));
}

// At most 6 iterations in the longest loop, plus its exit check.
#[kani::proof]
#[kani::unwind(7)]
fn harness_complex_expression_correct() {
    let ops = [
        ExprOp::LoadSlot(SlotIdx::new(0)),
        ExprOp::LoadSlot(SlotIdx::new(1)),
        ExprOp::Add,
        ExprOp::LoadSlot(SlotIdx::new(2)),
        ExprOp::Mul,
        ExprOp::Not,
    ];
    let result = check_expr_stack_bound(&ops, MAX_EXPRESSION_STACK);
    kani::assert(result.is_ok(), "complex expression should be valid");
    kani::assert(
        matches!(result, Ok(2)),
        "complex expression max depth should be 2",
    );
}

// At most 6 iterations in the longest loop, plus its exit check.
#[kani::proof]
#[kani::unwind(7)]
fn harness_extra_results_are_rejected() {
    // Preserve the original incomplete reductions as rejection cases.
    let load = ExprOp::LoadSlot(SlotIdx::new(0));
    let ops = [load, load, load, load, ExprOp::Add, ExprOp::Add];
    // Choose either incomplete reduction and prove the entire error message
    // by checking its length and an arbitrary byte position.
    let len = if kani::any::<bool>() { 5 } else { 6 };
    let result = check_expr_stack_bound(&ops[..len], MAX_EXPRESSION_STACK);
    let Err(CoreError::InvalidCompiledWorkflow { reason }) = result else {
        panic!("extra results must be rejected as an invalid workflow");
    };
    let expected = b"expression leaves non-single result";
    assert_eq!(reason.len(), expected.len());
    let index = kani::any::<usize>() % expected.len();
    assert_eq!(reason.as_bytes()[index], expected[index]);
}

// At most 7 iterations in the longest loop, plus its exit check.
#[kani::proof]
#[kani::unwind(8)]
fn harness_multiple_loads_max_correct() {
    let ops = [
        ExprOp::LoadSlot(SlotIdx::new(0)),
        ExprOp::LoadSlot(SlotIdx::new(1)),
        ExprOp::LoadSlot(SlotIdx::new(2)),
        ExprOp::LoadSlot(SlotIdx::new(3)),
        ExprOp::Add,
        ExprOp::Add,
        ExprOp::Add,
    ];
    let result = check_expr_stack_bound(&ops, MAX_EXPRESSION_STACK);
    kani::assert(result.is_ok(), "multiple loads should be valid");
    kani::assert(matches!(result, Ok(4)), "max depth before Add is 4");
}

const fn chain_ops<const N: usize>() -> [ExprOp; N] {
    let mut ops = [ExprOp::LoadConst(crate::ids::ConstIdx::new(0)); N];
    let mut index = 1usize;
    while index < N {
        if N % 2 == 0 && index == N - 1 {
            ops[index] = ExprOp::Not;
        } else if index % 2 == 1 {
            ops[index] = ExprOp::LoadConst(crate::ids::ConstIdx::new(0));
        } else {
            ops[index] = ExprOp::Add;
        }
        index += 1;
    }
    ops
}

const OVER_BOUND_OPS: [ExprOp; MAX_EXPRESSION_OPS + 1] = chain_ops::<{ MAX_EXPRESSION_OPS + 1 }>();

#[kani::proof]
// The operation-count check rejects before traversing the array.
#[kani::unwind(1)]
fn harness_expr_ops_over_bound_rejected() {
    let result = check_expr_stack_bound(&OVER_BOUND_OPS, MAX_EXPRESSION_STACK);
    kani::assert(
        matches!(result, Err(CoreError::ResourceLimitExceeded { .. })),
        "257 ops rejected as resource limit",
    );
}
