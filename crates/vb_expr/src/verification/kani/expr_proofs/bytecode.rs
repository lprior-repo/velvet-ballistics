use crate::ExprError;
use crate::expr_bytecode::{check_expr_stack_bound, const_fold_expr, push_constant};
use crate::parser::{ExprAst, ExprLiteral};
use vb_core::{ConstIdx, ConstValue, ExprOp};

#[kani::proof]
fn verify_push_constant_never_panics() {
    // Existing entries are opaque to push_constant. Include the full pool
    // and lengths that cannot be represented by ConstIdx.
    let mut constants = kani::arbitrary::any_vec_unbounded::<ConstValue>();
    let len = constants.len();
    let value: i64 = kani::any();
    let result = push_constant(ConstValue::I64(value), &mut constants);
    if len < usize::from(u16::MAX) {
        assert!(matches!(result, Ok(index) if usize::from(index.get()) == len));
        assert_eq!(constants.len(), len + 1);
        assert!(matches!(constants.last(), Some(ConstValue::I64(x)) if *x == value));
    } else {
        assert!(matches!(result, Err(ExprError::ConstantPoolOverflow)));
        assert_eq!(constants.len(), len);
    }
}

#[kani::proof]
fn verify_const_fold_literal_never_panics() {
    let value: i64 = kani::any();
    let ast = ExprAst::Literal(ExprLiteral::I64(value));
    assert!(matches!(const_fold_expr(&ast), Some(ConstValue::I64(x)) if x == value));
}

// LoadConst pushes once per instruction. The 65th load rejects before
// the suffix is read. One additional iteration covers loop termination.
#[kani::proof]
#[kani::unwind(66)]
fn verify_check_expr_stack_bound_never_panics() {
    const OPS: [ExprOp; 256] = [ExprOp::LoadConst(ConstIdx::new(0)); 256];
    // Every prefix, including empty and full, is a separate reachable input.
    let len = usize::from(kani::any::<u16>());
    kani::assume(len <= OPS.len());
    let result = check_expr_stack_bound(&OPS[..len]);
    if len == 1 {
        assert!(matches!(result, Ok(1)));
    } else {
        assert!(result.is_err());
    }
}

#[kani::proof]
#[kani::unwind(3)]
fn verify_short_stack_effects() {
    let load = ExprOp::LoadConst(ConstIdx::new(kani::any()));
    let second = match kani::any::<u8>() {
        0 => ExprOp::Add,
        1 => ExprOp::Not,
        _ => load,
    };
    let ops = [load, second];
    let len = kani::any::<usize>() % 3;
    let result = check_expr_stack_bound(&ops[..len]);
    match (len, second) {
        (1, _) | (2, ExprOp::Not) => assert!(matches!(result, Ok(1))),
        (2, ExprOp::Add) => assert!(matches!(result, Err(ExprError::StackUnderflow))),
        (0, _) => assert!(matches!(result, Err(ExprError::StackUnderflow))),
        _ => assert!(result.is_err()),
    }
}
