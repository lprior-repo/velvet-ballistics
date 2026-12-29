//! Edge cases of single operations and helpers: other operand types, empty inputs and
//! chained operators.
use super::{
    eval_binary_op, eval_expr_program, eval_expr_program_with_store, eval_helper,
    eval_helper_with_store, eval_unary_op,
};
use crate::expr_bytecode as bytecode;
use crate::lexer::{BinaryOp, UnaryOp, lex_expr};
use crate::parser::{ExprHelper, parse_expr};
use crate::{ExprError, ExprResult};
use proptest::{prop_assert, prop_assert_eq, test_runner::TestCaseResult};
use vb_core::limits::MAX_EXPRESSION_STACK;
use vb_core::value::Taint;
use vb_core::value_store::ValueStore;
use vb_core::{ConstIdx, ConstValue, ExprOp, ExprProgram, SlotIdx, SlotValue};

fn make_program(ops: Vec<ExprOp>) -> ExprResult<ExprProgram> {
    ExprProgram::try_from_ops(ops.into_boxed_slice()).map_err(|_| ExprError::StackOverflow {
        max: MAX_EXPRESSION_STACK,
    })
}

#[test]
fn eval_helper_with_store_contains_returns_false_for_absent_substring() -> TestCaseResult {
    let mut store = ValueStore::new();
    let haystack = store
        .insert_symbol(Box::<str>::from("hello world"))
        .map_err(|_| ExprError::UnexpectedEof)?;
    let needle = store
        .insert_symbol(Box::<str>::from("xyz"))
        .map_err(|_| ExprError::UnexpectedEof)?;
    let args = [SlotValue::Symbol(haystack), SlotValue::Symbol(needle)];
    let result = eval_helper_with_store(ExprHelper::Contains, &args, &mut store)?;
    prop_assert_eq!(result, SlotValue::Bool(false));
    Ok(())
}

#[test]
fn eval_helper_with_store_append_if_adds_item_when_true() -> TestCaseResult {
    let mut store = ValueStore::new();
    let list = store
        .insert_list(vec![SlotValue::I64(1)].into_boxed_slice())
        .map_err(|_| ExprError::UnexpectedEof)?;
    let args = [
        SlotValue::List(list),
        SlotValue::I64(2),
        SlotValue::Bool(true),
    ];
    let result = eval_helper_with_store(ExprHelper::AppendIf, &args, &mut store)?;
    let SlotValue::List(new_list_id) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected List from append_if".into(),
        }
        .into());
    };
    let items = store
        .list(new_list_id)
        .map_err(|_| ExprError::UnexpectedEof)?;
    prop_assert_eq!(items.len(), 2);
    Ok(())
}

#[test]
fn eval_helper_with_store_append_if_skips_item_when_false() -> TestCaseResult {
    let mut store = ValueStore::new();
    let list = store
        .insert_list(vec![SlotValue::I64(1)].into_boxed_slice())
        .map_err(|_| ExprError::UnexpectedEof)?;
    let args = [
        SlotValue::List(list),
        SlotValue::I64(2),
        SlotValue::Bool(false),
    ];
    let result = eval_helper_with_store(ExprHelper::AppendIf, &args, &mut store)?;
    let SlotValue::List(new_list_id) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected List from append_if".into(),
        }
        .into());
    };
    let items = store
        .list(new_list_id)
        .map_err(|_| ExprError::UnexpectedEof)?;
    prop_assert_eq!(items.len(), 1);
    Ok(())
}

#[test]
fn eval_helper_with_store_length_returns_zero_for_empty_list() -> TestCaseResult {
    let mut store = ValueStore::new();
    let list = store
        .insert_list(vec![].into_boxed_slice())
        .map_err(|_| ExprError::UnexpectedEof)?;
    let args = [SlotValue::List(list)];
    let result = eval_helper_with_store(ExprHelper::Length, &args, &mut store)?;
    prop_assert_eq!(result, SlotValue::I64(0));
    Ok(())
}

#[test]
fn eval_helper_with_store_length_returns_zero_for_empty_symbol() -> TestCaseResult {
    let mut store = ValueStore::new();
    let sym = store
        .insert_symbol(Box::<str>::from(""))
        .map_err(|_| ExprError::UnexpectedEof)?;
    let args = [SlotValue::Symbol(sym)];
    let result = eval_helper_with_store(ExprHelper::Length, &args, &mut store)?;
    prop_assert_eq!(result, SlotValue::I64(0));
    Ok(())
}

#[test]
fn eval_helper_with_store_length_returns_zero_for_empty_object() -> TestCaseResult {
    let mut store = ValueStore::new();
    let obj = store
        .insert_object(vec![].into_boxed_slice())
        .map_err(|_| ExprError::UnexpectedEof)?;
    let args = [SlotValue::Object(obj)];
    let result = eval_helper_with_store(ExprHelper::Length, &args, &mut store)?;
    prop_assert_eq!(result, SlotValue::I64(0));
    Ok(())
}

#[test]
fn eval_helper_with_store_length_rejects_i64() -> TestCaseResult {
    let mut store = ValueStore::new();
    let args = [SlotValue::I64(1)];
    let result = eval_helper_with_store(ExprHelper::Length, &args, &mut store);
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for length on i64".into(),
        }
        .into());
    };
    prop_assert_eq!(expected, "text, list, or object");
    prop_assert_eq!(found, "number");
    Ok(())
}

#[test]
fn eval_helper_with_store_count_returns_zero_for_empty_list() -> TestCaseResult {
    let mut store = ValueStore::new();
    let list = store
        .insert_list(vec![].into_boxed_slice())
        .map_err(|_| ExprError::UnexpectedEof)?;
    let args = [SlotValue::List(list)];
    let result = eval_helper_with_store(ExprHelper::Count, &args, &mut store)?;
    prop_assert_eq!(result, SlotValue::I64(0));
    Ok(())
}

#[test]
fn eval_helper_with_store_count_rejects_non_list() -> TestCaseResult {
    let mut store = ValueStore::new();
    let args = [SlotValue::I64(1)];
    let result = eval_helper_with_store(ExprHelper::Count, &args, &mut store);
    prop_assert!(
        matches!(result, Err(ExprError::TypeMismatch { .. })),
        "expected TypeMismatch, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn eval_helper_with_store_contains_returns_true_for_empty_needle() -> TestCaseResult {
    let mut store = ValueStore::new();
    let haystack = store
        .insert_symbol(Box::<str>::from("hello"))
        .map_err(|_| ExprError::UnexpectedEof)?;
    let needle = store
        .insert_symbol(Box::<str>::from(""))
        .map_err(|_| ExprError::UnexpectedEof)?;
    let args = [SlotValue::Symbol(haystack), SlotValue::Symbol(needle)];
    let result = eval_helper_with_store(ExprHelper::Contains, &args, &mut store)?;
    prop_assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}

#[test]
fn eval_helper_with_store_contains_returns_false_for_empty_haystack() -> TestCaseResult {
    let mut store = ValueStore::new();
    let haystack = store
        .insert_symbol(Box::<str>::from(""))
        .map_err(|_| ExprError::UnexpectedEof)?;
    let needle = store
        .insert_symbol(Box::<str>::from("x"))
        .map_err(|_| ExprError::UnexpectedEof)?;
    let args = [SlotValue::Symbol(haystack), SlotValue::Symbol(needle)];
    let result = eval_helper_with_store(ExprHelper::Contains, &args, &mut store)?;
    prop_assert_eq!(result, SlotValue::Bool(false));
    Ok(())
}

#[test]
fn eval_helper_with_store_starts_with_returns_false_for_non_prefix() -> TestCaseResult {
    let mut store = ValueStore::new();
    let text = store
        .insert_symbol(Box::<str>::from("hello world"))
        .map_err(|_| ExprError::UnexpectedEof)?;
    let prefix = store
        .insert_symbol(Box::<str>::from("xyz"))
        .map_err(|_| ExprError::UnexpectedEof)?;
    let args = [SlotValue::Symbol(text), SlotValue::Symbol(prefix)];
    let result = eval_helper_with_store(ExprHelper::StartsWith, &args, &mut store)?;
    prop_assert_eq!(result, SlotValue::Bool(false));
    Ok(())
}

#[test]
fn eval_helper_with_store_ends_with_returns_false_for_non_suffix() -> TestCaseResult {
    let mut store = ValueStore::new();
    let text = store
        .insert_symbol(Box::<str>::from("hello world"))
        .map_err(|_| ExprError::UnexpectedEof)?;
    let suffix = store
        .insert_symbol(Box::<str>::from("xyz"))
        .map_err(|_| ExprError::UnexpectedEof)?;
    let args = [SlotValue::Symbol(text), SlotValue::Symbol(suffix)];
    let result = eval_helper_with_store(ExprHelper::EndsWith, &args, &mut store)?;
    prop_assert_eq!(result, SlotValue::Bool(false));
    Ok(())
}

#[test]
fn eval_helper_with_store_starts_with_returns_true_for_empty_prefix() -> TestCaseResult {
    let mut store = ValueStore::new();
    let text = store
        .insert_symbol(Box::<str>::from("hello"))
        .map_err(|_| ExprError::UnexpectedEof)?;
    let prefix = store
        .insert_symbol(Box::<str>::from(""))
        .map_err(|_| ExprError::UnexpectedEof)?;
    let args = [SlotValue::Symbol(text), SlotValue::Symbol(prefix)];
    let result = eval_helper_with_store(ExprHelper::StartsWith, &args, &mut store)?;
    prop_assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}

#[test]
fn eval_helper_with_store_ends_with_returns_true_for_empty_suffix() -> TestCaseResult {
    let mut store = ValueStore::new();
    let text = store
        .insert_symbol(Box::<str>::from("hello"))
        .map_err(|_| ExprError::UnexpectedEof)?;
    let suffix = store
        .insert_symbol(Box::<str>::from(""))
        .map_err(|_| ExprError::UnexpectedEof)?;
    let args = [SlotValue::Symbol(text), SlotValue::Symbol(suffix)];
    let result = eval_helper_with_store(ExprHelper::EndsWith, &args, &mut store)?;
    prop_assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}

#[test]
fn eval_helper_with_store_merge_overwrites_overlapping_keys() -> TestCaseResult {
    use vb_core::value_store::ObjectField;
    let mut store = ValueStore::new();
    let key = vb_core::ids::SymbolId::new(1);
    let left = store
        .insert_object(
            vec![ObjectField {
                key,
                value: SlotValue::I64(10),
                taint: Taint::Clean,
            }]
            .into_boxed_slice(),
        )
        .map_err(|_| ExprError::UnexpectedEof)?;
    let right = store
        .insert_object(
            vec![ObjectField {
                key,
                value: SlotValue::I64(99),
                taint: Taint::Clean,
            }]
            .into_boxed_slice(),
        )
        .map_err(|_| ExprError::UnexpectedEof)?;
    let args = [SlotValue::Object(left), SlotValue::Object(right)];
    let result = eval_helper_with_store(ExprHelper::Merge, &args, &mut store)?;
    let SlotValue::Object(merged_id) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected Object from merge".into(),
        }
        .into());
    };
    let fields = store
        .object(merged_id)
        .map_err(|_| ExprError::UnexpectedEof)?;
    prop_assert_eq!(fields.len(), 1);
    prop_assert_eq!(
        fields.first().ok_or(ExprError::UnexpectedEof)?.value,
        SlotValue::I64(99)
    );
    Ok(())
}

#[test]
fn eval_helper_with_store_unique_all_same_returns_one_element() -> TestCaseResult {
    let mut store = ValueStore::new();
    let list = store
        .insert_list(
            vec![SlotValue::I64(7), SlotValue::I64(7), SlotValue::I64(7)].into_boxed_slice(),
        )
        .map_err(|_| ExprError::UnexpectedEof)?;
    let args = [SlotValue::List(list)];
    let result = eval_helper_with_store(ExprHelper::Unique, &args, &mut store)?;
    let SlotValue::List(unique_id) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected List from unique".into(),
        }
        .into());
    };
    let items = store
        .list(unique_id)
        .map_err(|_| ExprError::UnexpectedEof)?;
    prop_assert_eq!(items.len(), 1);
    prop_assert_eq!(
        *items.first().ok_or(ExprError::UnexpectedEof)?,
        SlotValue::I64(7)
    );
    Ok(())
}

#[test]
fn eval_helper_with_store_unique_already_unique_returns_same_count() -> TestCaseResult {
    let mut store = ValueStore::new();
    let list = store
        .insert_list(
            vec![SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)].into_boxed_slice(),
        )
        .map_err(|_| ExprError::UnexpectedEof)?;
    let args = [SlotValue::List(list)];
    let result = eval_helper_with_store(ExprHelper::Unique, &args, &mut store)?;
    let SlotValue::List(unique_id) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected List from unique".into(),
        }
        .into());
    };
    let items = store
        .list(unique_id)
        .map_err(|_| ExprError::UnexpectedEof)?;
    prop_assert_eq!(items.len(), 3);
    Ok(())
}

#[test]
fn eval_helper_with_store_sum_empty_list_returns_zero() -> TestCaseResult {
    let mut store = ValueStore::new();
    let list = store
        .insert_list(vec![].into_boxed_slice())
        .map_err(|_| ExprError::UnexpectedEof)?;
    let args = [SlotValue::List(list)];
    let result = eval_helper_with_store(ExprHelper::Sum, &args, &mut store)?;
    prop_assert_eq!(result, SlotValue::I64(0));
    Ok(())
}

#[test]
fn eval_helper_with_store_sum_single_element_returns_element() -> TestCaseResult {
    let mut store = ValueStore::new();
    let list = store
        .insert_list(vec![SlotValue::I64(42)].into_boxed_slice())
        .map_err(|_| ExprError::UnexpectedEof)?;
    let args = [SlotValue::List(list)];
    let result = eval_helper_with_store(ExprHelper::Sum, &args, &mut store)?;
    prop_assert_eq!(result, SlotValue::I64(42));
    Ok(())
}

#[test]
fn eval_helper_with_store_sum_rejects_non_i64_element() -> TestCaseResult {
    let mut store = ValueStore::new();
    let list = store
        .insert_list(vec![SlotValue::I64(1), SlotValue::Bool(true)].into_boxed_slice())
        .map_err(|_| ExprError::UnexpectedEof)?;
    let args = [SlotValue::List(list)];
    let result = eval_helper_with_store(ExprHelper::Sum, &args, &mut store);
    prop_assert!(
        matches!(result, Err(ExprError::TypeMismatch { .. })),
        "expected TypeMismatch, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn eval_helper_with_store_sum_rejects_non_list() -> TestCaseResult {
    let mut store = ValueStore::new();
    let args = [SlotValue::I64(1)];
    let result = eval_helper_with_store(ExprHelper::Sum, &args, &mut store);
    prop_assert!(
        matches!(result, Err(ExprError::TypeMismatch { .. })),
        "expected TypeMismatch, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn eval_helper_with_store_empty_returns_false_for_nonempty_object() -> TestCaseResult {
    use vb_core::value_store::ObjectField;
    let mut store = ValueStore::new();
    let obj = store
        .insert_object(
            vec![ObjectField {
                key: vb_core::ids::SymbolId::new(0),
                value: SlotValue::I64(1),
                taint: Taint::Clean,
            }]
            .into_boxed_slice(),
        )
        .map_err(|_| ExprError::UnexpectedEof)?;
    let args = [SlotValue::Object(obj)];
    let result = eval_helper_with_store(ExprHelper::Empty, &args, &mut store)?;
    prop_assert_eq!(result, SlotValue::Bool(false));
    Ok(())
}

#[test]
fn eval_helper_with_store_exists_returns_true_for_symbol() -> TestCaseResult {
    let mut store = ValueStore::new();
    let sym = store
        .insert_symbol(Box::<str>::from("hello"))
        .map_err(|_| ExprError::UnexpectedEof)?;
    let args = [SlotValue::Symbol(sym)];
    let result = eval_helper_with_store(ExprHelper::Exists, &args, &mut store)?;
    prop_assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}

#[test]
fn eval_expr_program_nested_arithmetic_with_precedence() -> TestCaseResult {
    let tokens = lex_expr("2 + 3 * 4 - 5")?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = bytecode::compile_expr_with_pool(&ast, &mut constants)?;
    let result = eval_expr_program(&program, &[], &constants)?;
    prop_assert_eq!(result, SlotValue::I64(9));
    Ok(())
}

#[test]
fn eval_expr_program_parenthesized_expression() -> TestCaseResult {
    let tokens = lex_expr("(2 + 3) * 4")?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = bytecode::compile_expr_with_pool(&ast, &mut constants)?;
    let result = eval_expr_program(&program, &[], &constants)?;
    prop_assert_eq!(result, SlotValue::I64(20));
    Ok(())
}

#[test]
fn eval_expr_program_mixed_comparison_and_boolean() -> TestCaseResult {
    let tokens = lex_expr("3 < 5 and 2 > 1")?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = bytecode::compile_expr_with_pool(&ast, &mut constants)?;
    let result = eval_expr_program(&program, &[], &constants)?;
    prop_assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}

#[test]
fn eval_expr_program_negative_in_arithmetic() -> TestCaseResult {
    let tokens = lex_expr("-5 + 10")?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = bytecode::compile_expr_with_pool(&ast, &mut constants)?;
    let result = eval_expr_program(&program, &[], &constants)?;
    prop_assert_eq!(result, SlotValue::I64(5));
    Ok(())
}

#[test]
fn eval_expr_program_triple_not() -> TestCaseResult {
    let tokens = lex_expr("not not not true")?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = bytecode::compile_expr_with_pool(&ast, &mut constants)?;
    let result = eval_expr_program(&program, &[], &constants)?;
    prop_assert_eq!(result, SlotValue::Bool(false));
    Ok(())
}

#[test]
fn f64_addition_returns_correct_value() -> TestCaseResult {
    let left =
        SlotValue::F64(vb_core::value::FiniteF64::new(1.5).map_err(|_| ExprError::UnexpectedEof)?);
    let right =
        SlotValue::F64(vb_core::value::FiniteF64::new(2.5).map_err(|_| ExprError::UnexpectedEof)?);
    let result = eval_binary_op(BinaryOp::Add, left, right)?;
    prop_assert_eq!(
        result,
        SlotValue::F64(vb_core::value::FiniteF64::new(4.0).map_err(|_| ExprError::UnexpectedEof)?)
    );
    Ok(())
}

#[test]
fn f64_subtraction_returns_correct_value() -> TestCaseResult {
    let left =
        SlotValue::F64(vb_core::value::FiniteF64::new(3.5).map_err(|_| ExprError::UnexpectedEof)?);
    let right =
        SlotValue::F64(vb_core::value::FiniteF64::new(1.0).map_err(|_| ExprError::UnexpectedEof)?);
    let result = eval_binary_op(BinaryOp::Sub, left, right)?;
    prop_assert_eq!(
        result,
        SlotValue::F64(vb_core::value::FiniteF64::new(2.5).map_err(|_| ExprError::UnexpectedEof)?)
    );
    Ok(())
}

#[test]
fn f64_multiplication_returns_correct_value() -> TestCaseResult {
    let left =
        SlotValue::F64(vb_core::value::FiniteF64::new(2.0).map_err(|_| ExprError::UnexpectedEof)?);
    let right =
        SlotValue::F64(vb_core::value::FiniteF64::new(3.5).map_err(|_| ExprError::UnexpectedEof)?);
    let result = eval_binary_op(BinaryOp::Mul, left, right)?;
    prop_assert_eq!(
        result,
        SlotValue::F64(vb_core::value::FiniteF64::new(7.0).map_err(|_| ExprError::UnexpectedEof)?)
    );
    Ok(())
}

#[test]
fn f64_division_returns_correct_value() -> TestCaseResult {
    let left =
        SlotValue::F64(vb_core::value::FiniteF64::new(7.0).map_err(|_| ExprError::UnexpectedEof)?);
    let right =
        SlotValue::F64(vb_core::value::FiniteF64::new(2.0).map_err(|_| ExprError::UnexpectedEof)?);
    let result = eval_binary_op(BinaryOp::Div, left, right)?;
    prop_assert_eq!(
        result,
        SlotValue::F64(vb_core::value::FiniteF64::new(3.5).map_err(|_| ExprError::UnexpectedEof)?)
    );
    Ok(())
}

#[test]
fn f64_negation_returns_correct_value() -> TestCaseResult {
    let value = SlotValue::F64(
        vb_core::value::FiniteF64::new(314.0 / 100.0).map_err(|_| ExprError::UnexpectedEof)?,
    );
    let result = eval_unary_op(UnaryOp::Neg, value)?;
    prop_assert_eq!(
        result,
        SlotValue::F64(
            vb_core::value::FiniteF64::new(-314.0 / 100.0).map_err(|_| ExprError::UnexpectedEof)?
        )
    );
    Ok(())
}

#[test]
fn f64_comparison_greater_than_returns_correct_bool() -> TestCaseResult {
    let left =
        SlotValue::F64(vb_core::value::FiniteF64::new(3.0).map_err(|_| ExprError::UnexpectedEof)?);
    let right =
        SlotValue::F64(vb_core::value::FiniteF64::new(1.0).map_err(|_| ExprError::UnexpectedEof)?);
    let result = eval_binary_op(BinaryOp::Gt, left, right)?;
    prop_assert_eq!(result, SlotValue::Bool(true));
    let result_false = eval_binary_op(BinaryOp::Gt, right, left)?;
    prop_assert_eq!(result_false, SlotValue::Bool(false));
    Ok(())
}

#[test]
fn f64_comparison_less_than_equal_returns_correct_bool() -> TestCaseResult {
    let left =
        SlotValue::F64(vb_core::value::FiniteF64::new(2.0).map_err(|_| ExprError::UnexpectedEof)?);
    let right =
        SlotValue::F64(vb_core::value::FiniteF64::new(2.0).map_err(|_| ExprError::UnexpectedEof)?);
    let result = eval_binary_op(BinaryOp::Lte, left, right)?;
    prop_assert_eq!(result, SlotValue::Bool(true));
    let left2 =
        SlotValue::F64(vb_core::value::FiniteF64::new(3.0).map_err(|_| ExprError::UnexpectedEof)?);
    let result_false = eval_binary_op(BinaryOp::Lte, left2, right)?;
    prop_assert_eq!(result_false, SlotValue::Bool(false));
    Ok(())
}

#[test]
fn f64_comparison_greater_equal_returns_correct_bool() -> TestCaseResult {
    let left =
        SlotValue::F64(vb_core::value::FiniteF64::new(2.0).map_err(|_| ExprError::UnexpectedEof)?);
    let right =
        SlotValue::F64(vb_core::value::FiniteF64::new(2.0).map_err(|_| ExprError::UnexpectedEof)?);
    let result = eval_binary_op(BinaryOp::Gte, left, right)?;
    prop_assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}

#[test]
fn f64_add_with_i64_coerces_to_number() -> TestCaseResult {
    let left =
        SlotValue::F64(vb_core::value::FiniteF64::new(1.5).map_err(|_| ExprError::UnexpectedEof)?);
    let right = SlotValue::I64(2);
    let result = eval_binary_op(BinaryOp::Add, left, right)?;
    prop_assert_eq!(
        result,
        SlotValue::F64(vb_core::value::FiniteF64::new(3.5).map_err(|_| ExprError::UnexpectedEof)?)
    );
    Ok(())
}

#[test]
fn f64_div_by_zero_produces_non_finite_float_error() -> TestCaseResult {
    let left =
        SlotValue::F64(vb_core::value::FiniteF64::new(1.0).map_err(|_| ExprError::UnexpectedEof)?);
    let right =
        SlotValue::F64(vb_core::value::FiniteF64::new(0.0).map_err(|_| ExprError::UnexpectedEof)?);
    let result = eval_binary_op(BinaryOp::Div, left, right);
    prop_assert!(matches!(result, Err(ExprError::NonFiniteFloat)));
    Ok(())
}

#[test]
fn i64_negation_of_zero_returns_zero() -> TestCaseResult {
    let result = eval_unary_op(UnaryOp::Neg, SlotValue::I64(0))?;
    prop_assert_eq!(result, SlotValue::I64(0));
    Ok(())
}

#[test]
fn i64_negation_of_negative_returns_positive() -> TestCaseResult {
    let result = eval_unary_op(UnaryOp::Neg, SlotValue::I64(-42))?;
    prop_assert_eq!(result, SlotValue::I64(42));
    Ok(())
}

#[test]
fn eval_program_with_no_ops_returns_stack_underflow() -> TestCaseResult {
    let program = ExprProgram {
        ops: vec![].into_boxed_slice(),
        max_stack: 0,
    };
    let result = eval_expr_program(&program, &[], &[]);
    prop_assert!(matches!(result, Err(ExprError::StackUnderflow)));
    Ok(())
}

#[test]
fn eval_program_with_null_slot_returns_stack_underflow() -> TestCaseResult {
    let program = ExprProgram {
        ops: vec![ExprOp::LoadSlot(SlotIdx::new(0))].into_boxed_slice(),
        max_stack: 1,
    };
    let slots: Vec<Option<SlotValue>> = vec![None];
    let result = eval_expr_program(&program, &slots, &[]);
    prop_assert!(matches!(result, Err(ExprError::StackUnderflow)));
    Ok(())
}

#[test]
fn eval_not_on_bool_false_returns_true() -> TestCaseResult {
    let result = eval_unary_op(UnaryOp::Not, SlotValue::Bool(false))?;
    prop_assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}

#[test]
fn eval_eq_null_vs_null_returns_true() -> TestCaseResult {
    let result = eval_binary_op(BinaryOp::Eq, SlotValue::Null, SlotValue::Null)?;
    prop_assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}

#[test]
fn eval_neq_null_vs_i64_returns_true() -> TestCaseResult {
    let result = eval_binary_op(BinaryOp::NotEq, SlotValue::Null, SlotValue::I64(1))?;
    prop_assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}

#[test]
fn eval_helper_exists_on_i64_returns_true() -> TestCaseResult {
    let args = [SlotValue::I64(1)];
    let result = eval_helper(ExprHelper::Exists, &args)?;
    prop_assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}

#[test]
fn eval_helper_exists_on_bool_returns_true() -> TestCaseResult {
    let args = [SlotValue::Bool(false)];
    let result = eval_helper(ExprHelper::Exists, &args)?;
    prop_assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}

#[test]
fn eval_helper_exists_on_f64_returns_true() -> TestCaseResult {
    let args = [SlotValue::F64(
        vb_core::value::FiniteF64::new(1.0).map_err(|_| ExprError::UnexpectedEof)?,
    )];
    let result = eval_helper(ExprHelper::Exists, &args)?;
    prop_assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}

#[test]
fn eval_helper_arity_mismatch_zero_args() {
    let args: &[SlotValue] = &[];
    let result = eval_helper(ExprHelper::Exists, args);
    assert!(matches!(result, Err(ExprError::HelperArityMismatch { .. })));
}

#[test]
fn eval_helper_arity_mismatch_two_args_for_unary() {
    let args = [SlotValue::I64(1), SlotValue::I64(2)];
    let result = eval_helper(ExprHelper::Length, &args);
    assert!(matches!(result, Err(ExprError::HelperArityMismatch { .. })));
}

#[test]
fn eval_helper_arity_mismatch_three_args_for_binary() {
    let args = [SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)];
    let result = eval_helper(ExprHelper::Contains, &args);
    assert!(matches!(result, Err(ExprError::HelperArityMismatch { .. })));
}

#[test]
fn integration_and_via_store_evaluates_both_operands() -> TestCaseResult {
    let mut store = ValueStore::new();
    let program = make_program(vec![
        ExprOp::LoadConst(ConstIdx::new(0)),
        ExprOp::LoadConst(ConstIdx::new(1)),
        ExprOp::And,
    ])?;
    let constants = vec![ConstValue::Bool(true), ConstValue::Bool(false)];
    let result = eval_expr_program_with_store(&program, &[], &constants, &mut store)?;
    prop_assert_eq!(result, SlotValue::Bool(false));
    Ok(())
}

#[test]
fn integration_or_via_store_evaluates_both_operands() -> TestCaseResult {
    let mut store = ValueStore::new();
    let program = make_program(vec![
        ExprOp::LoadConst(ConstIdx::new(0)),
        ExprOp::LoadConst(ConstIdx::new(1)),
        ExprOp::Or,
    ])?;
    let constants = vec![ConstValue::Bool(false), ConstValue::Bool(true)];
    let result = eval_expr_program_with_store(&program, &[], &constants, &mut store)?;
    prop_assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}

#[test]
fn and_rejects_f64_bool() -> TestCaseResult {
    let result = eval_binary_op(
        BinaryOp::And,
        SlotValue::F64(vb_core::value::FiniteF64::new(1.0).map_err(|_| ExprError::UnexpectedEof)?),
        SlotValue::Bool(true),
    );
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch".into(),
        }
        .into());
    };
    prop_assert_eq!(expected, "boolean");
    prop_assert_eq!(found, "number");
    Ok(())
}

#[test]
fn and_rejects_symbol_bool() -> TestCaseResult {
    let result = eval_binary_op(
        BinaryOp::And,
        SlotValue::Symbol(vb_core::ids::SymbolId::new(1)),
        SlotValue::Bool(true),
    );
    prop_assert!(
        matches!(result, Err(ExprError::TypeMismatch { .. })),
        "expected TypeMismatch, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn and_rejects_list_bool() -> TestCaseResult {
    let result = eval_binary_op(
        BinaryOp::And,
        SlotValue::List(vb_core::ids::ListId::new(1)),
        SlotValue::Bool(true),
    );
    prop_assert!(
        matches!(result, Err(ExprError::TypeMismatch { .. })),
        "expected TypeMismatch, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn and_rejects_object_bool() -> TestCaseResult {
    let result = eval_binary_op(
        BinaryOp::And,
        SlotValue::Object(vb_core::ids::ObjectId::new(1)),
        SlotValue::Bool(true),
    );
    prop_assert!(
        matches!(result, Err(ExprError::TypeMismatch { .. })),
        "expected TypeMismatch, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn or_rejects_symbol_bool() -> TestCaseResult {
    let result = eval_binary_op(
        BinaryOp::Or,
        SlotValue::Symbol(vb_core::ids::SymbolId::new(1)),
        SlotValue::Bool(true),
    );
    prop_assert!(
        matches!(result, Err(ExprError::TypeMismatch { .. })),
        "expected TypeMismatch, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn or_rejects_object_bool() -> TestCaseResult {
    let result = eval_binary_op(
        BinaryOp::Or,
        SlotValue::Object(vb_core::ids::ObjectId::new(1)),
        SlotValue::Bool(true),
    );
    prop_assert!(
        matches!(result, Err(ExprError::TypeMismatch { .. })),
        "expected TypeMismatch, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn integration_chained_and_with_type_mismatch_in_middle() -> TestCaseResult {
    let program = make_program(vec![
        ExprOp::LoadConst(ConstIdx::new(0)),
        ExprOp::LoadConst(ConstIdx::new(1)),
        ExprOp::And,
        ExprOp::LoadConst(ConstIdx::new(2)),
        ExprOp::And,
    ])?;
    let constants = vec![
        ConstValue::Bool(true),
        ConstValue::I64(1),
        ConstValue::Bool(true),
    ];
    let result = eval_expr_program(&program, &[], &constants);
    prop_assert!(
        matches!(result, Err(ExprError::TypeMismatch { .. })),
        "expected TypeMismatch, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn integration_chained_or_with_type_mismatch_in_middle() -> TestCaseResult {
    let program = make_program(vec![
        ExprOp::LoadConst(ConstIdx::new(0)),
        ExprOp::LoadConst(ConstIdx::new(1)),
        ExprOp::Or,
        ExprOp::LoadConst(ConstIdx::new(2)),
        ExprOp::Or,
    ])?;
    let constants = vec![
        ConstValue::Bool(false),
        ConstValue::Null,
        ConstValue::Bool(true),
    ];
    let result = eval_expr_program(&program, &[], &constants);
    prop_assert!(
        matches!(result, Err(ExprError::TypeMismatch { .. })),
        "expected TypeMismatch, got {:?}",
        result
    );
    Ok(())
}
