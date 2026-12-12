#![forbid(unsafe_code)]

use vb_core::value_store::ValueStore;
use vb_core::{ConstIdx, ConstValue, ExprOp, ExprProgram, SlotIdx, SlotValue};

use crate::bytecode;
use crate::lexer::lex_expr;
use crate::parser::parse_expr;
use crate::{ExprError, ExprResult};

use crate::eval::{BinaryOp, UnaryOp};
use crate::eval::{ExprHelper, eval_binary_op, eval_expr_program, eval_expr_program_with_store};

fn make_program(ops: Vec<ExprOp>) -> ExprResult<ExprProgram> {
    ExprProgram::try_from_ops(ops.into_boxed_slice()).map_err(|_| ExprError::StackOverflow {
        max: vb_core::limits::MAX_EXPRESSION_STACK,
    })
}

fn eval_with_const(program: &ExprProgram, constants: Vec<ConstValue>) -> ExprResult<SlotValue> {
    let slots: Vec<Option<SlotValue>> = Vec::new();
    eval_expr_program(program, &slots, &constants)
}


#[test]
fn and_returns_true_when_both_operands_are_true() -> ExprResult<()> {
    let left = SlotValue::Bool(true);
    let right = SlotValue::Bool(true);

    let result = eval_binary_op(BinaryOp::And, left, right)?;

    assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}


#[test]
fn and_returns_false_when_first_is_false_and_evaluates_right() -> ExprResult<()> {
    let left = SlotValue::Bool(false);
    let right = SlotValue::I64(0);

    let result = eval_binary_op(BinaryOp::And, left, right);

    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch since both operands evaluated".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "number");
    Ok(())
}


#[test]
fn and_returns_false_when_first_is_true_and_second_is_false() -> ExprResult<()> {
    let left = SlotValue::Bool(true);
    let right = SlotValue::Bool(false);

    let result = eval_binary_op(BinaryOp::And, left, right)?;

    assert_eq!(result, SlotValue::Bool(false));
    Ok(())
}


#[test]
fn or_returns_false_when_both_operands_are_false() -> ExprResult<()> {
    let left = SlotValue::Bool(false);
    let right = SlotValue::Bool(false);

    let result = eval_binary_op(BinaryOp::Or, left, right)?;

    assert_eq!(result, SlotValue::Bool(false));
    Ok(())
}


#[test]
fn or_returns_true_when_first_is_true_and_evaluates_right() -> ExprResult<()> {
    let left = SlotValue::Bool(true);
    let right = SlotValue::I64(0);

    let result = eval_binary_op(BinaryOp::Or, left, right);

    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch since both operands evaluated".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "number");
    Ok(())
}


#[test]
fn or_returns_true_when_first_is_false_and_second_is_true() -> ExprResult<()> {
    let left = SlotValue::Bool(false);
    let right = SlotValue::Bool(true);

    let result = eval_binary_op(BinaryOp::Or, left, right)?;

    assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}


#[test]
fn and_evaluates_both_operands_when_left_is_type_mismatch() -> ExprResult<()> {
    let left = SlotValue::I64(1);
    let right = SlotValue::Bool(true);

    let result = eval_binary_op(BinaryOp::And, left, right);

    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for I64".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "number");

    Ok(())
}

#[test]
fn and_evaluates_both_operands_error_accumulation_i64_left_f64_right() -> ExprResult<()> {
    let left = SlotValue::I64(1);
    let right = SlotValue::F64(vb_core::value::FiniteF64::new(1.0).unwrap());

    let result = eval_binary_op(BinaryOp::And, left, right);

    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "number");
    Ok(())
}


#[test]
fn or_evaluates_both_operands_when_left_is_type_mismatch() -> ExprResult<()> {
    let left = SlotValue::Null;
    let right = SlotValue::Bool(false);

    let result = eval_binary_op(BinaryOp::Or, left, right);

    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for Null".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "null");
    Ok(())
}

#[test]
fn or_evaluates_both_operands_error_accumulation_null_left_f64_right() -> ExprResult<()> {
    let left = SlotValue::Null;
    let right = SlotValue::F64(vb_core::value::FiniteF64::new(1.0).unwrap());

    let result = eval_binary_op(BinaryOp::Or, left, right);

    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "null");
    Ok(())
}


#[test]
fn and_false_false_returns_false() -> ExprResult<()> {
    let result = eval_binary_op(
        BinaryOp::And,
        SlotValue::Bool(false),
        SlotValue::Bool(false),
    )?;
    assert_eq!(result, SlotValue::Bool(false));
    Ok(())
}

#[test]
fn and_false_true_returns_false() -> ExprResult<()> {
    let result = eval_binary_op(BinaryOp::And, SlotValue::Bool(false), SlotValue::Bool(true))?;
    assert_eq!(result, SlotValue::Bool(false));
    Ok(())
}

#[test]
fn and_true_false_returns_false() -> ExprResult<()> {
    let result = eval_binary_op(BinaryOp::And, SlotValue::Bool(true), SlotValue::Bool(false))?;
    assert_eq!(result, SlotValue::Bool(false));
    Ok(())
}

#[test]
fn and_true_true_returns_true() -> ExprResult<()> {
    let result = eval_binary_op(BinaryOp::And, SlotValue::Bool(true), SlotValue::Bool(true))?;
    assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}


#[test]
fn or_false_false_returns_false() -> ExprResult<()> {
    let result = eval_binary_op(BinaryOp::Or, SlotValue::Bool(false), SlotValue::Bool(false))?;
    assert_eq!(result, SlotValue::Bool(false));
    Ok(())
}

#[test]
fn or_false_true_returns_true() -> ExprResult<()> {
    let result = eval_binary_op(BinaryOp::Or, SlotValue::Bool(false), SlotValue::Bool(true))?;
    assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}

#[test]
fn or_true_false_returns_true() -> ExprResult<()> {
    let result = eval_binary_op(BinaryOp::Or, SlotValue::Bool(true), SlotValue::Bool(false))?;
    assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}

#[test]
fn or_true_true_returns_true() -> ExprResult<()> {
    let result = eval_binary_op(BinaryOp::Or, SlotValue::Bool(true), SlotValue::Bool(true))?;
    assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}


#[test]
fn and_rejects_i64_i64() -> ExprResult<()> {
    let result = eval_binary_op(BinaryOp::And, SlotValue::I64(1), SlotValue::I64(2));
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for i64 and i64".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "number");
    Ok(())
}

#[test]
fn and_rejects_i64_bool() -> ExprResult<()> {
    let result = eval_binary_op(BinaryOp::And, SlotValue::I64(1), SlotValue::Bool(true));
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for i64 and bool".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "number");
    Ok(())
}

#[test]
fn and_rejects_bool_i64() -> ExprResult<()> {
    let result = eval_binary_op(BinaryOp::And, SlotValue::Bool(true), SlotValue::I64(1));
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for bool and i64".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "number");
    Ok(())
}

#[test]
fn or_rejects_null_bool() -> ExprResult<()> {
    let result = eval_binary_op(BinaryOp::Or, SlotValue::Null, SlotValue::Bool(true));
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for null or bool".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "null");
    Ok(())
}

#[test]
fn or_rejects_bool_null() -> ExprResult<()> {
    let result = eval_binary_op(BinaryOp::Or, SlotValue::Bool(true), SlotValue::Null);
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for bool or null".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "null");
    Ok(())
}

#[test]
fn or_rejects_i64_i64() -> ExprResult<()> {
    let result = eval_binary_op(BinaryOp::Or, SlotValue::I64(1), SlotValue::I64(2));
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for i64 or i64".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "number");
    Ok(())
}

#[test]
fn or_rejects_f64_bool() -> ExprResult<()> {
    let result = eval_binary_op(
        BinaryOp::Or,
        SlotValue::F64(vb_core::value::FiniteF64::new(1.0).unwrap()),
        SlotValue::Bool(true),
    );
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for f64 or bool".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "number");
    Ok(())
}


#[test]
fn and_rejects_null_null() -> ExprResult<()> {
    let result = eval_binary_op(BinaryOp::And, SlotValue::Null, SlotValue::Null);
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for null and null".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "null");
    Ok(())
}

#[test]
fn or_rejects_f64_f64() -> ExprResult<()> {
    let result = eval_binary_op(
        BinaryOp::Or,
        SlotValue::F64(vb_core::value::FiniteF64::new(1.0).unwrap()),
        SlotValue::F64(vb_core::value::FiniteF64::new(2.0).unwrap()),
    );
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for f64 or f64".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "number");
    Ok(())
}

#[test]
fn and_rejects_symbol_symbol() -> ExprResult<()> {
    let result = eval_binary_op(
        BinaryOp::And,
        SlotValue::Symbol(vb_core::ids::SymbolId::new(1)),
        SlotValue::Symbol(vb_core::ids::SymbolId::new(2)),
    );
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for symbol and symbol".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "symbol");
    Ok(())
}

#[test]
fn or_rejects_list_list() -> ExprResult<()> {
    let result = eval_binary_op(
        BinaryOp::Or,
        SlotValue::List(vb_core::ids::ListId::new(1)),
        SlotValue::List(vb_core::ids::ListId::new(2)),
    );
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for list or list".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "list");
    Ok(())
}

#[test]
fn and_rejects_object_object() -> ExprResult<()> {
    let result = eval_binary_op(
        BinaryOp::And,
        SlotValue::Object(vb_core::ids::ObjectId::new(1)),
        SlotValue::Object(vb_core::ids::ObjectId::new(2)),
    );
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for object and object".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "object");
    Ok(())
}


#[test]
fn integration_and_true_true() -> ExprResult<()> {
    let tokens = lex_expr("true and true")?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = bytecode::compile_expr_with_pool(&ast, &mut constants)?;
    let result = eval_expr_program(&program, &[], &constants)?;
    assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}

#[test]
fn integration_and_false_any() -> ExprResult<()> {
    let tokens = lex_expr("false and 1")?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = bytecode::compile_expr_with_pool(&ast, &mut constants)?;
    let result = eval_expr_program(&program, &[], &constants);
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for non-bool right operand".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "number");
    Ok(())
}

#[test]
fn integration_or_true_any() -> ExprResult<()> {
    let tokens = lex_expr("true or 1")?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = bytecode::compile_expr_with_pool(&ast, &mut constants)?;
    let result = eval_expr_program(&program, &[], &constants);
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for non-bool right operand".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "number");
    Ok(())
}

#[test]
fn integration_or_false_false() -> ExprResult<()> {
    let tokens = lex_expr("false or false")?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = bytecode::compile_expr_with_pool(&ast, &mut constants)?;
    let result = eval_expr_program(&program, &[], &constants)?;
    assert_eq!(result, SlotValue::Bool(false));
    Ok(())
}

#[test]
fn integration_and_type_mismatch_left_i64() -> ExprResult<()> {
    let tokens = lex_expr("1 and true")?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = bytecode::compile_expr_with_pool(&ast, &mut constants)?;
    let result = eval_expr_program(&program, &[], &constants);
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for 1 and true".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "number");
    Ok(())
}

#[test]
fn integration_or_type_mismatch_left_null() -> ExprResult<()> {
    let tokens = lex_expr("null or true")?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = bytecode::compile_expr_with_pool(&ast, &mut constants)?;
    let result = eval_expr_program(&program, &[], &constants);
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for null or true".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "null");
    Ok(())
}

#[test]
fn integration_and_both_type_mismatch() -> ExprResult<()> {
    let tokens = lex_expr("1 and 2")?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = bytecode::compile_expr_with_pool(&ast, &mut constants)?;
    let result = eval_expr_program(&program, &[], &constants);
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for 1 and 2".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "number");
    Ok(())
}

#[test]
fn integration_or_both_type_mismatch() -> ExprResult<()> {
    let tokens = lex_expr("1 or 2")?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = bytecode::compile_expr_with_pool(&ast, &mut constants)?;
    let result = eval_expr_program(&program, &[], &constants);
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for 1 or 2".into(),
        });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "number");
    Ok(())
}


#[test]
fn integration_chained_and() -> ExprResult<()> {
    let tokens = lex_expr("true and true and true")?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = bytecode::compile_expr_with_pool(&ast, &mut constants)?;
    let result = eval_expr_program(&program, &[], &constants)?;
    assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}

#[test]
fn integration_chained_or() -> ExprResult<()> {
    let tokens = lex_expr("false or false or true")?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = bytecode::compile_expr_with_pool(&ast, &mut constants)?;
    let result = eval_expr_program(&program, &[], &constants)?;
    assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}

#[test]
fn integration_mixed_and_or() -> ExprResult<()> {
    let tokens = lex_expr("(true and false) or true")?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = bytecode::compile_expr_with_pool(&ast, &mut constants)?;
    let result = eval_expr_program(&program, &[], &constants)?;
    assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}


#[cfg(test)]
mod proptests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn proptest_and_is_commutative_for_bools() {
        proptest!(|(a: bool, b: bool)| {
            let left = SlotValue::Bool(a);
            let right = SlotValue::Bool(b);
            let result_ab = eval_binary_op(BinaryOp::And, left, right).unwrap();
            let result_ba = eval_binary_op(BinaryOp::And, right, left).unwrap();
            prop_assert_eq!(result_ab, result_ba);
        });
    }

    #[test]
    fn proptest_or_is_commutative_for_bools() {
        proptest!(|(a: bool, b: bool)| {
            let left = SlotValue::Bool(a);
            let right = SlotValue::Bool(b);
            let result_ab = eval_binary_op(BinaryOp::Or, left, right).unwrap();
            let result_ba = eval_binary_op(BinaryOp::Or, right, left).unwrap();
            prop_assert_eq!(result_ab, result_ba);
        });
    }

    #[test]
    fn proptest_and_false_left_always_false() {
        let left = SlotValue::Bool(false);
        let right_bools = [SlotValue::Bool(false), SlotValue::Bool(true)];
        for right in right_bools {
            let result = eval_binary_op(BinaryOp::And, left, right).unwrap();
            prop_assert_eq!(result, SlotValue::Bool(false));
        }

        let right_non_bools = [
            SlotValue::I64(0),
            SlotValue::F64(vb_core::value::FiniteF64::new(0.0).unwrap()),
            SlotValue::Null,
        ];
        for right in right_non_bools {
            let result = eval_binary_op(BinaryOp::And, left, right);
            prop_assert!(matches!(result, Err(ExprError::TypeMismatch { .. })));
        }
    }

    #[test]
    fn proptest_or_true_left_always_true() {
        let left = SlotValue::Bool(true);
        let right_bools = [SlotValue::Bool(false), SlotValue::Bool(true)];
        for right in right_bools {
            let result = eval_binary_op(BinaryOp::Or, left, right).unwrap();
            prop_assert_eq!(result, SlotValue::Bool(true));
        }

        let right_non_bools = [
            SlotValue::I64(0),
            SlotValue::F64(vb_core::value::FiniteF64::new(0.0).unwrap()),
            SlotValue::Null,
        ];
        for right in right_non_bools {
            let result = eval_binary_op(BinaryOp::Or, left, right);
            prop_assert!(matches!(result, Err(ExprError::TypeMismatch { .. })));
        }
    }

    #[test]
    fn proptest_and_requires_both_bools() {
        let non_bools = [
            SlotValue::I64(1),
            SlotValue::F64(vb_core::value::FiniteF64::new(1.0).unwrap()),
            SlotValue::Null,
            SlotValue::Symbol(vb_core::ids::SymbolId::new(1)),
        ];

        for left in &non_bools {
            let result = eval_binary_op(BinaryOp::And, *left, SlotValue::Bool(true));
            prop_assert!(matches!(result, Err(ExprError::TypeMismatch { .. })));
        }

        for right in &non_bools {
            let result = eval_binary_op(BinaryOp::And, SlotValue::Bool(true), *right);
            prop_assert!(matches!(result, Err(ExprError::TypeMismatch { .. })));
        }
    }

    #[test]
    fn proptest_or_requires_both_bools() {
        let non_bools = [
            SlotValue::I64(1),
            SlotValue::F64(vb_core::value::FiniteF64::new(1.0).unwrap()),
            SlotValue::Null,
            SlotValue::Symbol(vb_core::ids::SymbolId::new(1)),
        ];

        for left in &non_bools {
            let result = eval_binary_op(BinaryOp::Or, *left, SlotValue::Bool(true));
            prop_assert!(matches!(result, Err(ExprError::TypeMismatch { .. })));
        }

        for right in &non_bools {
            let result = eval_binary_op(BinaryOp::Or, SlotValue::Bool(false), *right);
            prop_assert!(matches!(result, Err(ExprError::TypeMismatch { .. })));
        }
    }
}


#[test]
fn integration_and_via_store_evaluates_both_operands() -> ExprResult<()> {
    let mut store = ValueStore::new();
    let program = make_program(vec![
        ExprOp::LoadConst(ConstIdx::new(0)),
        ExprOp::LoadConst(ConstIdx::new(1)),
        ExprOp::And,
    ])?;
    let constants = vec![ConstValue::Bool(true), ConstValue::Bool(false)];
    let result = eval_expr_program_with_store(&program, &[], &constants, &mut store)?;
    assert_eq!(result, SlotValue::Bool(false));
    Ok(())
}

#[test]
fn integration_or_via_store_evaluates_both_operands() -> ExprResult<()> {
    let mut store = ValueStore::new();
    let program = make_program(vec![
        ExprOp::LoadConst(ConstIdx::new(0)),
        ExprOp::LoadConst(ConstIdx::new(1)),
        ExprOp::Or,
    ])?;
    let constants = vec![ConstValue::Bool(false), ConstValue::Bool(true)];
    let result = eval_expr_program_with_store(&program, &[], &constants, &mut store)?;
    assert_eq!(result, SlotValue::Bool(true));
    Ok(())
}


#[test]
fn and_rejects_f64_bool() -> ExprResult<()> {
    let result = eval_binary_op(
        BinaryOp::And,
        SlotValue::F64(vb_core::value::FiniteF64::new(1.0).map_err(|_| ExprError::UnexpectedEof)?),
        SlotValue::Bool(true),
    );
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken { token: "expected TypeMismatch".into() });
    };
    assert_eq!(expected, "boolean");
    assert_eq!(found, "number");
    Ok(())
}

#[test]
fn and_rejects_symbol_bool() -> ExprResult<()> {
    let result = eval_binary_op(
        BinaryOp::And,
        SlotValue::Symbol(vb_core::ids::SymbolId::new(1)),
        SlotValue::Bool(true),
    );
    assert!(matches!(result, Err(ExprError::TypeMismatch { .. })));
    Ok(())
}

#[test]
fn and_rejects_list_bool() -> ExprResult<()> {
    let result = eval_binary_op(
        BinaryOp::And,
        SlotValue::List(vb_core::ids::ListId::new(1)),
        SlotValue::Bool(true),
    );
    assert!(matches!(result, Err(ExprError::TypeMismatch { .. })));
    Ok(())
}

#[test]
fn and_rejects_object_bool() -> ExprResult<()> {
    let result = eval_binary_op(
        BinaryOp::And,
        SlotValue::Object(vb_core::ids::ObjectId::new(1)),
        SlotValue::Bool(true),
    );
    assert!(matches!(result, Err(ExprError::TypeMismatch { .. })));
    Ok(())
}

#[test]
fn or_rejects_symbol_bool() -> ExprResult<()> {
    let result = eval_binary_op(
        BinaryOp::Or,
        SlotValue::Symbol(vb_core::ids::SymbolId::new(1)),
        SlotValue::Bool(true),
    );
    assert!(matches!(result, Err(ExprError::TypeMismatch { .. })));
    Ok(())
}

#[test]
fn or_rejects_object_bool() -> ExprResult<()> {
    let result = eval_binary_op(
        BinaryOp::Or,
        SlotValue::Object(vb_core::ids::ObjectId::new(1)),
        SlotValue::Bool(true),
    );
    assert!(matches!(result, Err(ExprError::TypeMismatch { .. })));
    Ok(())
}


#[test]
fn integration_chained_and_with_type_mismatch_in_middle() -> ExprResult<()> {
    let program = make_program(vec![
        ExprOp::LoadConst(ConstIdx::new(0)),
        ExprOp::LoadConst(ConstIdx::new(1)),
        ExprOp::And,
        ExprOp::LoadConst(ConstIdx::new(2)),
        ExprOp::And,
    ])?;
    let constants = vec![ConstValue::Bool(true), ConstValue::I64(1), ConstValue::Bool(true)];
    let result = eval_expr_program(&program, &[], &constants);
    assert!(matches!(result, Err(ExprError::TypeMismatch { .. })));
    Ok(())
}

#[test]
fn integration_chained_or_with_type_mismatch_in_middle() -> ExprResult<()> {
    let program = make_program(vec![
        ExprOp::LoadConst(ConstIdx::new(0)),
        ExprOp::LoadConst(ConstIdx::new(1)),
        ExprOp::Or,
        ExprOp::LoadConst(ConstIdx::new(2)),
        ExprOp::Or,
    ])?;
    let constants = vec![ConstValue::Bool(false), ConstValue::Null, ConstValue::Bool(true)];
    let result = eval_expr_program(&program, &[], &constants);
    assert!(matches!(result, Err(ExprError::TypeMismatch { .. })));
    Ok(())
}


#[test]
fn and_not_true_not_false_returns_false() -> ExprResult<()> {
    let result = eval_binary_op(
        BinaryOp::And,
        SlotValue::Bool(false),
        SlotValue::Bool(false),
    )?;
    assert_eq!(result, SlotValue::Bool(false));
    Ok(())
}

#[cfg(test)]
#[cfg(kani)]
mod kani_verification {
    use super::*;
    use vb_core::SlotValue;

    #[kani::proof]
    fn verify_eval_binary_op_and_never_panics() {
        let left: SlotValue = kani::any();
        let right: SlotValue = kani::any();
        let _ = eval_binary_op(BinaryOp::And, left, right);
    }

    #[kani::proof]
    fn verify_eval_binary_op_or_never_panics() {
        let left: SlotValue = kani::any();
        let right: SlotValue = kani::any();
        let _ = eval_binary_op(BinaryOp::Or, left, right);
    }

    #[kani::proof]
    fn verify_eval_binary_op_add_never_panics() {
        let left: SlotValue = kani::any();
        let right: SlotValue = kani::any();
        let _ = eval_binary_op(BinaryOp::Add, left, right);
    }

    #[kani::proof]
    fn verify_eval_binary_op_sub_never_panics() {
        let left: SlotValue = kani::any();
        let right: SlotValue = kani::any();
        let _ = eval_binary_op(BinaryOp::Sub, left, right);
    }

    #[kani::proof]
    fn verify_eval_binary_op_mul_never_panics() {
        let left: SlotValue = kani::any();
        let right: SlotValue = kani::any();
        let _ = eval_binary_op(BinaryOp::Mul, left, right);
    }

    #[kani::proof]
    fn verify_eval_binary_op_div_never_panics() {
        let left: SlotValue = kani::any();
        let right: SlotValue = kani::any();
        let _ = eval_binary_op(BinaryOp::Div, left, right);
    }

    #[kani::proof]
    fn verify_eval_unary_op_not_never_panics() {
        let value: SlotValue = kani::any();
        let _ = eval_unary_op(UnaryOp::Not, value);
    }

    #[kani::proof]
    fn verify_eval_unary_op_neg_never_panics() {
        let value: SlotValue = kani::any();
        let _ = eval_unary_op(UnaryOp::Neg, value);
    }

    #[kani::proof]
    fn verify_eval_binary_op_eq_never_panics() {
        let left: SlotValue = kani::any();
        let right: SlotValue = kani::any();
        let _ = eval_binary_op(BinaryOp::Eq, left, right);
    }

    #[kani::proof]
    fn verify_eval_binary_op_cmp_never_panics() {
        let left: SlotValue = kani::any();
        let right: SlotValue = kani::any();
        let _ = eval_binary_op(BinaryOp::Lt, left, right);
        let _ = eval_binary_op(BinaryOp::Lte, left, right);
        let _ = eval_binary_op(BinaryOp::Gt, left, right);
        let _ = eval_binary_op(BinaryOp::Gte, left, right);
    }
}
