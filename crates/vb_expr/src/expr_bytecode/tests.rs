#![forbid(unsafe_code)]

mod adversarial;

#[cfg(test)]
#[path = "unary_negation_tests.rs"]
mod unary_negation_tests;

use proptest::prop_assert;
use proptest::prop_assert_eq;
use proptest::prop_assert_ne;
use proptest::test_runner::TestCaseError;
use proptest::test_runner::TestCaseResult;
use vb_core::{ConstIdx, ConstValue, ExprOp, SlotIdx, SlotValue};

#[allow(unused_imports)]
use crate::ExprError;
#[allow(unused_imports)]
use crate::bytecode::{
    ReferenceResolver, check_expr_stack_bound, compile_expr, compile_expr_to_bytecode,
    compile_expr_with_pool, compile_expr_with_resolver, const_fold_expr, push_constant,
};
use crate::lexer::lex_expr;
use crate::parser::parse_expr;

#[allow(dead_code)]
fn resolve_test_reference(reference: &str) -> Option<SlotIdx> {
    match reference {
        "$a" => Some(SlotIdx::new(0)),
        "$b" => Some(SlotIdx::new(1)),
        "$c" => Some(SlotIdx::new(2)),
        "$x" => Some(SlotIdx::new(3)),
        _ => None,
    }
}

#[test]
fn compiles_binary_addition() -> TestCaseResult {
    let (program, constants) = compile_with_pool("1 + 2 * 3")?;
    let expected_ops = vec![
        ExprOp::LoadConst(ConstIdx::new(0)),
        ExprOp::LoadConst(ConstIdx::new(1)),
        ExprOp::LoadConst(ConstIdx::new(2)),
        ExprOp::Mul,
        ExprOp::Add,
    ];
    prop_assert_eq!(program.ops.as_ref(), expected_ops.as_slice());
    prop_assert_eq!(
        constants,
        vec![ConstValue::I64(1), ConstValue::I64(2), ConstValue::I64(3)]
    );
    prop_assert_eq!(program.max_stack, 3);
    Ok(())
}

#[test]
fn compiles_not_negation() -> TestCaseResult {
    let (program, constants) = compile_with_pool("not -1")?;
    let expected_ops = vec![
        ExprOp::LoadConst(ConstIdx::new(0)),
        ExprOp::LoadConst(ConstIdx::new(1)),
        ExprOp::Mul,
        ExprOp::Not,
    ];
    prop_assert_eq!(program.ops.as_ref(), expected_ops.as_slice());
    prop_assert_eq!(constants, vec![ConstValue::I64(-1), ConstValue::I64(1)]);
    prop_assert_eq!(program.max_stack, 2);
    Ok(())
}

#[test]
fn compiles_helper_call() -> TestCaseResult {
    let (program, constants) = compile_with_pool("contains(1, 2)")?;
    let expected_ops = vec![
        ExprOp::LoadConst(ConstIdx::new(0)),
        ExprOp::LoadConst(ConstIdx::new(1)),
        ExprOp::Contains,
    ];
    prop_assert_eq!(program.ops.as_ref(), expected_ops.as_slice());
    prop_assert_eq!(
        constants.as_slice(),
        &[ConstValue::I64(1), ConstValue::I64(2)]
    );
    Ok(())
}

#[test]
fn constant_folds_addition() -> TestCaseResult {
    let tokens = lex_expr("1 + 2")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::I64(3)));
    Ok(())
}

#[test]
fn constant_folds_boolean_logic() -> TestCaseResult {
    let tokens = lex_expr("true and false")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::Bool(false)));
    Ok(())
}

#[test]
fn does_not_fold_references() -> TestCaseResult {
    let tokens = lex_expr("$x + 1")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, None);
    Ok(())
}

#[test]
fn compiles_all_comparison_ops() -> crate::ExprResult<()> {
    compile("1 == 2")?;
    compile("1 != 2")?;
    compile("1 < 2")?;
    compile("1 <= 2")?;
    compile("1 > 2")?;
    compile("1 >= 2")?;
    Ok(())
}

#[test]
fn compiles_all_arithmetic_ops() -> crate::ExprResult<()> {
    compile("1 + 2")?;
    compile("1 - 2")?;
    compile("1 * 2")?;
    compile("1 / 2")?;
    Ok(())
}

#[test]
fn compiles_float_literal_to_f64_constant() -> TestCaseResult {
    let (program, constants) = compile_with_pool("3.14")?;
    let expected_ops = vec![ExprOp::LoadConst(ConstIdx::new(0))];
    prop_assert_eq!(program.ops.as_ref(), expected_ops.as_slice());
    prop_assert_eq!(constants.len(), 1);
    let Some(ConstValue::F64(finite)) = constants.first() else {
        return Err(crate::ExprError::UnexpectedToken {
            token: "expected ConstValue::F64".into(),
        }
        .into());
    };
    prop_assert_eq!(finite.get(), 314.0 / 100.0);
    Ok(())
}

#[test]
fn compiles_float_literal_with_leading_zero() -> TestCaseResult {
    let (_program, constants) = compile_with_pool("0.5")?;
    prop_assert_eq!(constants.len(), 1);
    let Some(ConstValue::F64(finite)) = constants.first() else {
        return Err(crate::ExprError::UnexpectedToken {
            token: "expected ConstValue::F64".into(),
        }
        .into());
    };
    prop_assert_eq!(finite.get(), 0.5);
    Ok(())
}

#[test]
fn constant_folds_float_literal() -> TestCaseResult {
    let tokens = lex_expr("2.5")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    let Some(ConstValue::F64(finite)) = folded else {
        return Err(crate::ExprError::UnexpectedToken {
            token: "expected ConstValue::F64 from folding".into(),
        }
        .into());
    };
    prop_assert_eq!(finite.get(), 2.5);
    Ok(())
}

#[test]
fn compiles_all_helpers() -> crate::ExprResult<()> {
    compile_expr("contains($a, $b)", &resolve_test_reference)?;
    compile_expr("starts_with($a, $b)", &resolve_test_reference)?;
    compile_expr("ends_with($a, $b)", &resolve_test_reference)?;
    compile_expr("has($a, $b)", &resolve_test_reference)?;
    compile_expr("exists($a)", &resolve_test_reference)?;
    compile_expr("length($a)", &resolve_test_reference)?;
    compile_expr("empty($a)", &resolve_test_reference)?;
    compile_expr("append($a, $b)", &resolve_test_reference)?;
    compile_expr("append_if($a, $b, $c)", &resolve_test_reference)?;
    compile_expr("merge($a, $b)", &resolve_test_reference)?;
    compile_expr("sum($a)", &resolve_test_reference)?;
    compile_expr("count($a)", &resolve_test_reference)?;
    compile_expr("unique($a)", &resolve_test_reference)?;
    Ok(())
}

#[test]
fn unresolved_reference_is_typed_error() -> TestCaseResult {
    let result = compile_expr("$missing + 1", &resolve_test_reference);
    prop_assert!(
        matches!(
            result,
            Err(crate::ExprError::InvalidReference { reference }) if reference == "$missing"
        ),
        "expected unresolved $missing"
    );
    Ok(())
}

#[test]
fn resolver_drives_reference_lowering() -> TestCaseResult {
    let (program, constants) = compile_expr("$a + 1", &resolve_test_reference)?;
    let expected_ops = vec![
        ExprOp::LoadSlot(SlotIdx::new(0)),
        ExprOp::LoadConst(ConstIdx::new(0)),
        ExprOp::Add,
    ];
    prop_assert_eq!(program.ops.as_ref(), expected_ops.as_slice());
    prop_assert_eq!(constants, vec![ConstValue::I64(1)]);
    Ok(())
}

#[test]
fn rejects_text_literals_explicitly() {
    let result = compile_with_pool("\"hello\"");
    assert!(matches!(
        result,
        Err(crate::ExprError::UnsupportedLiteral { literal }) if literal == "text"
    ));
}

#[test]
fn compile_expr_to_bytecode_produces_non_empty_bytecode() -> TestCaseResult {
    let tokens = lex_expr("1 + 2")?;
    let ast = parse_expr(&tokens)?;
    let (program, _constants) = compile_expr_to_bytecode(&ast)?;
    prop_assert!(
        !program.ops.is_empty(),
        "bytecode should contain at least one op"
    );
    Ok(())
}

#[test]
fn compile_expr_to_bytecode_returns_the_pool_used_by_its_program() -> TestCaseResult {
    let tokens = lex_expr("1 + 2")?;
    let ast = parse_expr(&tokens)?;
    let (program, constants) = compile_expr_to_bytecode(&ast)?;
    prop_assert_eq!(
        constants.as_slice(),
        &[ConstValue::I64(1), ConstValue::I64(2)]
    );
    let result = crate::eval::eval_expr_program(&program, &[], &constants)?;
    prop_assert_eq!(result, SlotValue::I64(3));
    Ok(())
}

#[test]
fn compile_expr_to_bytecode_roundtrips_with_eval() -> TestCaseResult {
    let tokens = lex_expr("3 + 4 * 2")?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = compile_expr_with_pool(&ast, &mut constants)?;
    let result = crate::eval::eval_expr_program(&program, &[], &constants)?;
    prop_assert_eq!(result, vb_core::SlotValue::I64(11));
    Ok(())
}

#[test]
fn f64_literal_roundtrips_through_eval() -> TestCaseResult {
    let tokens = lex_expr("3.14")?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = compile_expr_with_pool(&ast, &mut constants)?;
    let result = crate::eval::eval_expr_program(&program, &[], &constants)?;
    let vb_core::SlotValue::F64(finite) = result else {
        return Err(crate::ExprError::UnexpectedToken {
            token: "expected SlotValue::F64".into(),
        }
        .into());
    };
    prop_assert_eq!(finite.get(), 314.0 / 100.0);
    Ok(())
}

#[test]
fn f64_arithmetic_roundtrips_through_eval() -> TestCaseResult {
    let tokens = lex_expr("1.5 + 2.5")?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = compile_expr_with_pool(&ast, &mut constants)?;
    let result = crate::eval::eval_expr_program(&program, &[], &constants)?;
    let vb_core::SlotValue::F64(finite) = result else {
        return Err(crate::ExprError::UnexpectedToken {
            token: "expected SlotValue::F64".into(),
        }
        .into());
    };
    prop_assert_eq!(finite.get(), 4.0);
    Ok(())
}

#[test]
fn f64_rejected_or_implemented() -> TestCaseResult {
    let tokens = lex_expr("3.14")?;
    let ast = parse_expr(&tokens)?;
    prop_assert_eq!(
        crate::typecheck::typecheck_expr(&ast, &crate::typecheck::TypeContext::new())?,
        crate::typecheck::ExprType::F64
    );
    let (program, constants) = compile_with_pool("3.14")?;
    let result = crate::eval::eval_expr_program(&program, &[], &constants)?;
    prop_assert!(
        matches!(result, vb_core::SlotValue::F64(finite) if finite.get() == 314.0 / 100.0)
    );
    let (program, constants) = compile_with_pool("1.5 + 2.5")?;
    let result = crate::eval::eval_expr_program(&program, &[], &constants)?;
    prop_assert!(matches!(result, vb_core::SlotValue::F64(finite) if finite.get() == 4.0));
    let (program, constants) = compile_with_pool("1.0 / 0.0")?;
    let result = crate::eval::eval_expr_program(&program, &[], &constants);
    prop_assert!(matches!(result, Err(crate::ExprError::NonFiniteFloat)));
    let overflowing = format!("1{}.0", "0".repeat(400));
    let lexed = lex_expr(&overflowing);
    prop_assert!(matches!(lexed, Err(crate::ExprError::NonFiniteFloat)));
    Ok(())
}

#[test]
fn compile_expr_with_pool_uses_constant_pool() -> TestCaseResult {
    let tokens = lex_expr("10 + 20")?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let _program = compile_expr_with_pool(&ast, &mut constants)?;
    prop_assert_eq!(constants.len(), 2);
    prop_assert_eq!(constants.first(), Some(&ConstValue::I64(10)));
    prop_assert_eq!(constants.get(1), Some(&ConstValue::I64(20)));
    Ok(())
}

#[test]
fn compile_expr_with_resolver_resolves_variables() -> TestCaseResult {
    let (program, constants) = compile_expr("$a + 1", &resolve_test_reference)?;
    prop_assert_eq!(constants, vec![ConstValue::I64(1)]);
    let ops = program.ops.as_ref();
    let first_is_load_slot = ops
        .first()
        .is_some_and(|op| matches!(op, ExprOp::LoadSlot(idx) if idx.get() == 0));
    prop_assert!(first_is_load_slot, "first op should be LoadSlot(0)");
    Ok(())
}

#[test]
fn check_expr_stack_bound_returns_ok_within_limit() -> TestCaseResult {
    let ops = vec![
        ExprOp::LoadConst(ConstIdx::new(0)),
        ExprOp::LoadConst(ConstIdx::new(1)),
        ExprOp::Add,
    ];
    let max_stack = check_expr_stack_bound(&ops)?;
    prop_assert_eq!(max_stack, 2, "two loads then one add peaks at depth 2");
    Ok(())
}

#[allow(dead_code)]
fn compile(source: &str) -> crate::ExprResult<crate::bytecode::ExprProgram> {
    let tokens = lex_expr(source)?;
    let ast = parse_expr(&tokens)?;
    compile_expr_to_bytecode(&ast).map(|(program, _constants)| program)
}

#[test]
fn text_literal_in_expression_returns_clear_error() -> TestCaseResult {
    let tokens = lex_expr(r#""hello""#)?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let result = compile_expr_with_pool(&ast, &mut constants);
    let Err(crate::ExprError::UnsupportedLiteral { literal }) = result else {
        return Err(TestCaseError::fail(format!(
            "expected UnsupportedLiteral error, got {result:?}"
        )));
    };
    prop_assert_eq!(literal, "text");
    Ok(())
}

#[allow(dead_code)]
fn compile_with_pool(
    source: &str,
) -> crate::ExprResult<(crate::bytecode::ExprProgram, Vec<ConstValue>)> {
    let tokens = lex_expr(source)?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = compile_expr_with_pool(&ast, &mut constants)?;
    Ok((program, constants))
}

#[test]
fn constant_folds_eq_true() -> TestCaseResult {
    let tokens = lex_expr("5 == 5")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::Bool(true)));
    Ok(())
}

#[test]
fn constant_folds_eq_false() -> TestCaseResult {
    let tokens = lex_expr("5 == 3")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::Bool(false)));
    Ok(())
}

#[test]
fn constant_folds_neq_true() -> TestCaseResult {
    let tokens = lex_expr("5 != 3")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::Bool(true)));
    Ok(())
}

#[test]
fn constant_folds_lt_true() -> TestCaseResult {
    let tokens = lex_expr("3 < 5")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::Bool(true)));
    Ok(())
}

#[test]
fn constant_folds_lt_false() -> TestCaseResult {
    let tokens = lex_expr("5 < 3")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::Bool(false)));
    Ok(())
}

#[test]
fn constant_folds_gte_true() -> TestCaseResult {
    let tokens = lex_expr("5 >= 3")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::Bool(true)));
    Ok(())
}

#[test]
fn constant_folds_lte_equal() -> TestCaseResult {
    let tokens = lex_expr("3 <= 3")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::Bool(true)));
    Ok(())
}

#[test]
fn constant_folds_subtraction() -> TestCaseResult {
    let tokens = lex_expr("10 - 3")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::I64(7)));
    Ok(())
}

#[test]
fn constant_folds_multiplication() -> TestCaseResult {
    let tokens = lex_expr("6 * 7")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::I64(42)));
    Ok(())
}

#[test]
fn constant_folds_not_true() -> TestCaseResult {
    let tokens = lex_expr("not true")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::Bool(false)));
    Ok(())
}

#[test]
fn constant_folds_not_false() -> TestCaseResult {
    let tokens = lex_expr("not false")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::Bool(true)));
    Ok(())
}

#[test]
fn constant_folds_negation() -> TestCaseResult {
    let tokens = lex_expr("-5")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::I64(-5)));
    Ok(())
}

#[test]
fn constant_folds_nested_arithmetic() -> TestCaseResult {
    let tokens = lex_expr("2 + 3 * 4")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::I64(14)));
    Ok(())
}

#[test]
fn compiles_deeply_nested_arithmetic() -> TestCaseResult {
    let (program, _) = compile_with_pool("1 + 2 + 3 + 4 + 5 + 6 + 7 + 8 + 9 + 10")?;
    prop_assert_ne!(program.ops.len(), 0);
    Ok(())
}

#[test]
fn compiles_parenthesized_expression() -> TestCaseResult {
    let (program, constants) = compile_with_pool("(1 + 2) * 3")?;
    let expected_ops = vec![
        ExprOp::LoadConst(ConstIdx::new(0)),
        ExprOp::LoadConst(ConstIdx::new(1)),
        ExprOp::Add,
        ExprOp::LoadConst(ConstIdx::new(2)),
        ExprOp::Mul,
    ];
    prop_assert_eq!(program.ops.as_ref(), expected_ops.as_slice());
    prop_assert_eq!(
        constants,
        vec![ConstValue::I64(1), ConstValue::I64(2), ConstValue::I64(3)]
    );
    Ok(())
}

#[test]
fn compiles_comparison_expression() -> TestCaseResult {
    let (program, constants) = compile_with_pool("1 > 2")?;
    let expected_ops = vec![
        ExprOp::LoadConst(ConstIdx::new(0)),
        ExprOp::LoadConst(ConstIdx::new(1)),
        ExprOp::Gt,
    ];
    prop_assert_eq!(program.ops.as_ref(), expected_ops.as_slice());
    prop_assert_eq!(
        constants.as_slice(),
        &[ConstValue::I64(1), ConstValue::I64(2)]
    );
    Ok(())
}

#[test]
fn compiles_mixed_boolean_comparison() -> TestCaseResult {
    let (program, _) = compile_with_pool("1 < 2 and 3 > 2")?;
    prop_assert_ne!(program.ops.len(), 0);
    Ok(())
}

#[test]
fn push_constant_returns_correct_index() -> TestCaseResult {
    let mut constants: Vec<ConstValue> = vec![ConstValue::I64(1), ConstValue::I64(2)];
    let idx = push_constant(ConstValue::I64(3), &mut constants)?;
    prop_assert_eq!(idx, ConstIdx::new(2));
    prop_assert_eq!(
        constants,
        vec![ConstValue::I64(1), ConstValue::I64(2), ConstValue::I64(3)],
        "pool must contain the two seeded constants plus the pushed one in order"
    );
    Ok(())
}

#[test]
fn check_expr_stack_bound_with_single_load() -> TestCaseResult {
    let ops = vec![ExprOp::LoadConst(ConstIdx::new(0))];
    let max_stack = check_expr_stack_bound(&ops)?;
    prop_assert_eq!(max_stack, 1);
    Ok(())
}

#[test]
fn check_expr_stack_bound_with_one_op_consumed() -> TestCaseResult {
    let ops = vec![ExprOp::LoadConst(ConstIdx::new(0)), ExprOp::Not];
    let max_stack = check_expr_stack_bound(&ops)?;
    prop_assert_eq!(max_stack, 1);
    Ok(())
}

#[test]
fn check_expr_stack_bound_accepts_64_and_rejects_65() {
    // Reduce to one result so surplus operands cannot mask an off-by-one.
    let load = ExprOp::LoadConst(ConstIdx::new(0));
    let mut ops = vec![load; 64];
    ops.extend([ExprOp::Add; 63]);
    assert_eq!(check_expr_stack_bound(&ops), Ok(64));

    ops.insert(0, load);
    ops.push(ExprOp::Add);
    assert_eq!(
        check_expr_stack_bound(&ops),
        Err(ExprError::StackOverflow { max: 64 })
    );
}

#[test]
fn check_expr_stack_bound_rejects_underflow() -> TestCaseResult {
    let ops = vec![ExprOp::Add];
    let result = check_expr_stack_bound(&ops);
    prop_assert!(matches!(result, Err(ExprError::StackUnderflow)));
    Ok(())
}

#[test]
fn compile_with_resolver_uses_slots_for_multiple_refs() -> TestCaseResult {
    let (program, _) = compile_expr("$a * $b", &resolve_test_reference)?;
    let ops = program.ops.as_ref();
    prop_assert_eq!(ops.len(), 3);
    prop_assert!(matches!(ops.first(), Some(ExprOp::LoadSlot(_))));
    prop_assert!(matches!(ops.get(1), Some(ExprOp::LoadSlot(_))));
    Ok(())
}

#[test]
fn compile_reports_stack_overflow_instead_of_bytecode_too_long() {
    use crate::parser::{ExprAst, ExprLiteral};

    let depth = usize::from(vb_core::limits::MAX_EXPRESSION_STACK);
    let mut ast = ExprAst::Literal(ExprLiteral::I64(1));
    for _ in 0..depth {
        ast = ExprAst::Binary {
            op: crate::lexer::BinaryOp::Add,
            left: Box::new(ExprAst::Literal(ExprLiteral::I64(1))),
            right: Box::new(ast),
        };
    }

    let mut constants = Vec::new();
    assert_eq!(
        compile_expr_with_pool(&ast, &mut constants),
        Err(ExprError::StackOverflow {
            max: vb_core::limits::MAX_EXPRESSION_STACK,
        })
    );

    let mut resolver_constants = Vec::new();
    assert_eq!(
        compile_expr_with_resolver(&ast, &mut resolver_constants, &resolve_test_reference),
        Err(ExprError::StackOverflow {
            max: vb_core::limits::MAX_EXPRESSION_STACK,
        })
    );
}
