#![forbid(unsafe_code)]
//! Tests for the expression bytecode evaluator.
//!
//! Extracted from `eval.rs` to satisfy the 300-line file limit. The test
//! bodies themselves were further split into focused include! chunks so
//! every file stays under the 1500-line `test_in_src` cap:
//!
//! - `expr_eval_tests_core.rs`   basic evaluator + BDD + adversarial +
//!                                helper-type-mismatch tests
//! - `expr_eval_tests_store.rs`  security regression + store-aware
//!                                (`ValueStore`) helper tests
//! - `expr_eval_tests_logic.rs`  edge cases + F64 arithmetic +
//!                                AND/OR short-circuit + proptest invariants
//! - `expr_eval_tests_mixed.rs`  mixed I64/F64 promotion (vb-cofe1)
//!
//! All test functions, helper functions, and `use` imports remain in the
//! `tests` module scope so behavior is preserved bit-for-bit.

#[cfg(test)]
#[allow(clippy::panic_in_result_fn)]
mod tests {
    use crate::eval::{
        eval_binary_op, eval_expr_program, eval_expr_program_with_store, eval_helper,
        eval_helper_with_store, eval_unary_op,
    };
    use crate::lexer::{BinaryOp, UnaryOp};
    use crate::parser::ExprHelper;
    use crate::{ExprError, ExprResult};
    use proptest;
    use proptest::prelude::*;
    use vb_core::limits::MAX_EXPRESSION_STACK;
    use vb_core::value::FiniteF64;
    use vb_core::value::Taint;
    use vb_core::value_store::ValueStore;
    use vb_core::{ConstIdx, ConstValue, ExprOp, ExprProgram, SlotIdx, SlotValue};

    fn make_f64(value: f64) -> FiniteF64 {
        FiniteF64::new(value).expect("expected finite f64")
    }

    fn make_program(ops: Vec<ExprOp>) -> ExprResult<ExprProgram> {
        ExprProgram::try_from_ops(ops.into_boxed_slice()).map_err(|_| ExprError::StackOverflow {
            max: MAX_EXPRESSION_STACK,
        })
    }

    fn eval_with_const(program: &ExprProgram, constants: Vec<ConstValue>) -> ExprResult<SlotValue> {
        let slots: Vec<Option<SlotValue>> = Vec::new();
        eval_expr_program(program, &slots, &constants)
    }

    include!("expr_eval_tests_core.rs");
    include!("expr_eval_tests_store.rs");
    include!("expr_eval_tests_logic.rs");
    include!("expr_eval_tests_mixed.rs");

    #[test]
    fn eval_rejects_directly_constructed_program_exceeding_max_ops() {
        let len = vb_core::limits::MAX_EXPRESSION_OPS.saturating_add(1);
        let mut ops = Vec::with_capacity(len);
        ops.push(ExprOp::LoadConst(ConstIdx::new(0)));
        ops.resize(len, ExprOp::Not);
        let program = ExprProgram {
            ops: ops.into_boxed_slice(),
            max_stack: 1,
        };
        let constants = [ConstValue::Bool(true)];
        assert_eq!(
            eval_expr_program(&program, &[], &constants),
            Err(ExprError::BytecodeTooLong {
                len,
                max: vb_core::limits::MAX_EXPRESSION_OPS,
            })
        );
    }

    #[test]
    fn vm_append_if_propagates_condition_taint_to_result_list() -> ExprResult<()> {
        for condition_flag in [false, true] {
            let mut store = ValueStore::new();
            let base = store
                .insert_list_with_taint(Box::from([SlotValue::I64(1)]), Box::from([Taint::Clean]))
                .map_err(|_| ExprError::UnexpectedEof)?;
            let cond_source = store
                .insert_list_with_taint(
                    Box::from([SlotValue::I64(i64::from(condition_flag))]),
                    Box::from([Taint::Secret]),
                )
                .map_err(|_| ExprError::UnexpectedEof)?;
            let outer = store
                .insert_list(Box::from([]))
                .map_err(|_| ExprError::UnexpectedEof)?;
            let program = make_program(vec![
                ExprOp::LoadSlot(SlotIdx::new(2)),
                ExprOp::LoadSlot(SlotIdx::new(0)),
                ExprOp::LoadConst(ConstIdx::new(0)),
                ExprOp::LoadSlot(SlotIdx::new(1)),
                ExprOp::Sum,
                ExprOp::LoadConst(ConstIdx::new(1)),
                ExprOp::Eq,
                ExprOp::AppendIf,
                ExprOp::Append,
            ])?;
            let slots = [
                Some(SlotValue::List(base)),
                Some(SlotValue::List(cond_source)),
                Some(SlotValue::List(outer)),
            ];
            let constants = [ConstValue::I64(9), ConstValue::I64(1)];
            let SlotValue::List(outer_res) =
                eval_expr_program_with_store(&program, &slots, &constants, &mut store)?
            else {
                return Err(ExprError::UnexpectedEof);
            };
            let (SlotValue::List(inner_res), list_taint) = store
                .list_item_with_taint(outer_res, 0)
                .map_err(|_| ExprError::UnexpectedEof)?
            else {
                return Err(ExprError::UnexpectedEof);
            };
            assert_eq!(list_taint, Taint::Secret);
            if condition_flag {
                assert_eq!(
                    store
                        .list_item_with_taint(inner_res, 1)
                        .map_err(|_| ExprError::UnexpectedEof)?,
                    (SlotValue::I64(9), Taint::Clean)
                );
            } else {
                assert_eq!(
                    store
                        .list(inner_res)
                        .map_err(|_| ExprError::UnexpectedEof)?
                        .len(),
                    1
                );
            }
        }
        Ok(())
    }

    #[test]
    fn vm_has_propagates_object_field_taint() -> ExprResult<()> {
        use vb_core::value_store::ObjectField;
        let mut store = ValueStore::new();
        let k_clean = store
            .insert_symbol("clean")
            .map_err(|_| ExprError::UnexpectedEof)?;
        let k_secret = store
            .insert_symbol("secret")
            .map_err(|_| ExprError::UnexpectedEof)?;
        let k_suffix = store
            .insert_symbol("suffix")
            .map_err(|_| ExprError::UnexpectedEof)?;
        let k_missing = store
            .insert_symbol("missing")
            .map_err(|_| ExprError::UnexpectedEof)?;
        let obj = store
            .insert_object(Box::from([
                ObjectField::with_taint(k_clean, SlotValue::I64(1), Taint::Clean),
                ObjectField::with_taint(k_secret, SlotValue::I64(2), Taint::Secret),
                ObjectField::with_taint(k_suffix, SlotValue::I64(3), Taint::TimeDependent),
            ]))
            .map_err(|_| ExprError::UnexpectedEof)?;
        let empty = store
            .insert_list(Box::from([]))
            .map_err(|_| ExprError::UnexpectedEof)?;
        let program = make_program(vec![
            ExprOp::LoadSlot(SlotIdx::new(0)),
            ExprOp::LoadSlot(SlotIdx::new(1)),
            ExprOp::LoadSlot(SlotIdx::new(2)),
            ExprOp::Has,
            ExprOp::Append,
        ])?;
        for (query_key, expected_val, expected_taint) in [
            (k_clean, true, Taint::Clean),
            (k_secret, true, Taint::Secret),
            (k_missing, false, Taint::TimeDependent),
        ] {
            let slots = [
                Some(SlotValue::List(empty)),
                Some(SlotValue::Object(obj)),
                Some(SlotValue::Symbol(query_key)),
            ];
            let SlotValue::List(result) =
                eval_expr_program_with_store(&program, &slots, &[], &mut store)?
            else {
                return Err(ExprError::UnexpectedEof);
            };
            assert_eq!(
                store
                    .list_item_with_taint(result, 0)
                    .map_err(|_| ExprError::UnexpectedEof)?,
                (SlotValue::Bool(expected_val), expected_taint)
            );
        }
        Ok(())
    }

    #[test]
    fn vm_merge_propagates_object_field_taint_and_preserves_order() -> ExprResult<()> {
        use vb_core::value_store::ObjectField;
        let mut store = ValueStore::new();
        let k_a = store
            .insert_symbol("a")
            .map_err(|_| ExprError::UnexpectedEof)?;
        let k_b = store
            .insert_symbol("b")
            .map_err(|_| ExprError::UnexpectedEof)?;
        let k_c = store
            .insert_symbol("c")
            .map_err(|_| ExprError::UnexpectedEof)?;
        let left = store
            .insert_object(Box::from([
                ObjectField::with_taint(k_a, SlotValue::I64(1), Taint::Secret),
                ObjectField::with_taint(k_b, SlotValue::I64(2), Taint::Clean),
            ]))
            .map_err(|_| ExprError::UnexpectedEof)?;
        let right = store
            .insert_object(Box::from([
                ObjectField::with_taint(k_b, SlotValue::I64(20), Taint::Random),
                ObjectField::with_taint(k_a, SlotValue::I64(10), Taint::Clean),
                ObjectField::with_taint(k_c, SlotValue::I64(30), Taint::DerivedFromSecret),
            ]))
            .map_err(|_| ExprError::UnexpectedEof)?;
        let empty = store
            .insert_list(Box::from([]))
            .map_err(|_| ExprError::UnexpectedEof)?;
        let program = make_program(vec![
            ExprOp::LoadSlot(SlotIdx::new(0)),
            ExprOp::LoadSlot(SlotIdx::new(1)),
            ExprOp::LoadSlot(SlotIdx::new(2)),
            ExprOp::Merge,
            ExprOp::Append,
        ])?;
        let slots = [
            Some(SlotValue::List(empty)),
            Some(SlotValue::Object(left)),
            Some(SlotValue::Object(right)),
        ];
        let SlotValue::List(result) =
            eval_expr_program_with_store(&program, &slots, &[], &mut store)?
        else {
            return Err(ExprError::UnexpectedEof);
        };
        let (SlotValue::Object(merged), merged_taint) = store
            .list_item_with_taint(result, 0)
            .map_err(|_| ExprError::UnexpectedEof)?
        else {
            return Err(ExprError::UnexpectedEof);
        };
        assert_eq!(merged_taint, Taint::Random);
        let fields = store.object(merged).map_err(|_| ExprError::UnexpectedEof)?;
        assert_eq!(
            fields,
            &[
                ObjectField::with_taint(k_a, SlotValue::I64(10), Taint::Secret),
                ObjectField::with_taint(k_b, SlotValue::I64(20), Taint::Random),
                ObjectField::with_taint(k_c, SlotValue::I64(30), Taint::DerivedFromSecret),
            ]
        );
        Ok(())
    }

    #[test]
    fn vm_unique_deduplicates_signed_zero_and_preserves_order_and_taint() -> ExprResult<()> {
        let mut store = ValueStore::new();
        let neg_zero = FiniteF64::new(-0.0).map_err(|_| ExprError::UnexpectedEof)?;
        let pos_zero = FiniteF64::new(0.0).map_err(|_| ExprError::UnexpectedEof)?;
        let list = store
            .insert_list_with_taint(
                Box::from([
                    SlotValue::F64(neg_zero),
                    SlotValue::I64(5),
                    SlotValue::F64(pos_zero),
                    SlotValue::I64(5),
                ]),
                Box::from([
                    Taint::Clean,
                    Taint::DerivedFromSecret,
                    Taint::Secret,
                    Taint::Clean,
                ]),
            )
            .map_err(|_| ExprError::UnexpectedEof)?;
        let result =
            eval_helper_with_store(ExprHelper::Unique, &[SlotValue::List(list)], &mut store)?;
        let SlotValue::List(unique_id) = result else {
            return Err(ExprError::UnexpectedEof);
        };
        assert_eq!(
            store
                .list(unique_id)
                .map_err(|_| ExprError::UnexpectedEof)?,
            &[SlotValue::F64(neg_zero), SlotValue::I64(5)]
        );
        assert_eq!(
            store
                .list_item_with_taint(unique_id, 0)
                .map_err(|_| ExprError::UnexpectedEof)?,
            (SlotValue::F64(neg_zero), Taint::Secret)
        );
        assert_eq!(
            store
                .list_item_with_taint(unique_id, 1)
                .map_err(|_| ExprError::UnexpectedEof)?,
            (SlotValue::I64(5), Taint::DerivedFromSecret)
        );
        Ok(())
    }
}
