
    #[test]
    fn edge_f64_mixed_with_i64_addition_promotes() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::Add,
            SlotValue::F64(make_f64(2.5)?),
            SlotValue::I64(2),
        )?;
        prop_assert_eq!(result, SlotValue::F64(make_f64(4.5)?));
        let result = eval_binary_op(
            BinaryOp::Add,
            SlotValue::I64(3),
            SlotValue::F64(make_f64(0.5)?),
        )?;
        prop_assert_eq!(result, SlotValue::F64(make_f64(3.5)?));
        let rounded = vb_core::value::FiniteF64::new(314.0 / 100.0)?;
        let result = eval_binary_op(BinaryOp::Add, SlotValue::F64(rounded), SlotValue::I64(1))?;
        prop_assert_eq!(result, SlotValue::F64(vb_core::value::FiniteF64::new(4.140000000000001)?));
        prop_assert_eq!(eval_binary_op(BinaryOp::Add, SlotValue::I64(1), SlotValue::F64(rounded))?, result);
        Ok(())
    }

    #[test]
    fn edge_f64_mixed_with_i64_comparison_promotes() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::Lt,
            SlotValue::F64(make_f64(1.0)?),
            SlotValue::I64(2),
        )?;
        prop_assert_eq!(result, SlotValue::Bool(true));
        let result = eval_binary_op(
            BinaryOp::Gte,
            SlotValue::I64(2),
            SlotValue::F64(make_f64(2.0)?),
        )?;
        prop_assert_eq!(result, SlotValue::Bool(true));
        prop_assert_eq!(eval_binary_op(BinaryOp::Gt, SlotValue::I64(2), SlotValue::F64(make_f64(1.0)?))?, SlotValue::Bool(true));
        Ok(())
    }

    #[test]
    fn edge_mixed_with_non_number_still_rejects() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::Add, SlotValue::Bool(true), SlotValue::I64(1));
        let Err(ExprError::TypeMismatch { expected, .. }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for Bool + I64".into(),
            }.into());
        };
        prop_assert_eq!(expected, "number");
        let result = eval_binary_op(
            BinaryOp::Mul,
            SlotValue::F64(make_f64(2.0)?),
            SlotValue::Null,
        );
        let Err(ExprError::TypeMismatch { expected, .. }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for F64 * Null".into(),
            }.into());
        };
        prop_assert_eq!(expected, "number");
        Ok(())
    }

    #[test]
    fn edge_parenthesized_groups_override_precedence() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("(1 + 2) * (3 + 4)")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants)?;
        prop_assert_eq!(result, SlotValue::I64(21));
        Ok(())
    }

    #[test]
    fn edge_comparison_lower_precedence_than_arithmetic() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("1 + 2 < 3 + 4")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants)?;
        prop_assert_eq!(result, SlotValue::Bool(true));
        Ok(())
    }

    #[test]
    fn edge_boolean_equality_and_inequality() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("true == true")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants)?;
        prop_assert_eq!(result, SlotValue::Bool(true));

        let tokens = crate::lexer::lex_expr("true != false")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants)?;
        prop_assert_eq!(result, SlotValue::Bool(true));

        let tokens = crate::lexer::lex_expr("true == false")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants)?;
        prop_assert_eq!(result, SlotValue::Bool(false));

        let tokens = crate::lexer::lex_expr("false != false")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants)?;
        prop_assert_eq!(result, SlotValue::Bool(false));
        Ok(())
    }

    #[test]
    fn edge_comparison_boundary_on_equal_values() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::Lt, SlotValue::I64(5), SlotValue::I64(5))?;
        prop_assert_eq!(result, SlotValue::Bool(false), "5 < 5 should be false");

        let result = eval_binary_op(BinaryOp::Lte, SlotValue::I64(5), SlotValue::I64(5))?;
        prop_assert_eq!(result, SlotValue::Bool(true), "5 <= 5 should be true");

        let result = eval_binary_op(BinaryOp::Gt, SlotValue::I64(5), SlotValue::I64(5))?;
        prop_assert_eq!(result, SlotValue::Bool(false), "5 > 5 should be false");

        let result = eval_binary_op(BinaryOp::Gte, SlotValue::I64(5), SlotValue::I64(5))?;
        prop_assert_eq!(result, SlotValue::Bool(true), "5 >= 5 should be true");
        Ok(())
    }

    #[test]
    fn edge_negation_of_negative_returns_positive() -> TestCaseResult {
        let result = eval_unary_op(UnaryOp::Neg, SlotValue::I64(-42))?;
        prop_assert_eq!(result, SlotValue::I64(42));
        Ok(())
    }

    #[test]
    fn edge_logical_and_or_all_combinations() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::And,
            SlotValue::Bool(false),
            SlotValue::Bool(false),
        )?;
        prop_assert_eq!(result, SlotValue::Bool(false), "false and false");

        let result = eval_binary_op(BinaryOp::Or, SlotValue::Bool(true), SlotValue::Bool(true))?;
        prop_assert_eq!(result, SlotValue::Bool(true), "true or true");

        let result = eval_binary_op(BinaryOp::Or, SlotValue::Bool(false), SlotValue::Bool(false))?;
        prop_assert_eq!(result, SlotValue::Bool(false), "false or false");
        Ok(())
    }

    #[test]
    fn edge_left_associative_subtraction_e2e() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("100 - 50 - 25")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants)?;
        prop_assert_eq!(result, SlotValue::I64(25));
        Ok(())
    }

    #[test]
    fn edge_negative_division_e2e() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("0 - 100")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program_neg100 = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;

        let tokens = crate::lexer::lex_expr("0 - 10")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants2 = Vec::new();
        let program_neg10 = crate::bytecode::compile_expr_with_pool(&ast, &mut constants2)?;

        let neg100_result = eval_expr_program(&program_neg100, &[], &constants)?;
        let neg10_result = eval_expr_program(&program_neg10, &[], &constants2)?;

        let result = eval_binary_op(BinaryOp::Div, neg100_result, neg10_result)?;
        prop_assert_eq!(result, SlotValue::I64(10));
        Ok(())
    }

    #[test]
    fn edge_not_binds_tighter_than_or() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("not true or true")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants)?;
        prop_assert_eq!(
            result,
            SlotValue::Bool(true),
            "not true or true should be true"
        );
        Ok(())
    }

    #[test]
    fn edge_whitespace_only_rejected_by_parser() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("   \t  \n  ")?;
        let result = crate::parser::parse_expr(&tokens);
        let Err(ExprError::UnexpectedToken { token }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected UnexpectedToken for whitespace-only".into(),
            }.into());
        };
        prop_assert!(
            token.contains("End"),
            "whitespace-only should produce End token error, got: {token}"
        );
        Ok(())
    }


    #[test]
    fn eval_binary_op_f64_adds_two_finite_values() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::Add,
            SlotValue::F64(make_f64(1.5)?),
            SlotValue::F64(make_f64(2.5)?),
        )?;
        prop_assert_eq!(result, SlotValue::F64(make_f64(4.0)?));
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_subtracts_two_finite_values() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::Sub,
            SlotValue::F64(make_f64(10.0)?),
            SlotValue::F64(make_f64(3.0)?),
        )?;
        prop_assert_eq!(result, SlotValue::F64(make_f64(7.0)?));
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_multiplies_two_finite_values() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::Mul,
            SlotValue::F64(make_f64(6.0)?),
            SlotValue::F64(make_f64(7.0)?),
        )?;
        prop_assert_eq!(result, SlotValue::F64(make_f64(42.0)?));
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_divides_two_finite_values() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::Div,
            SlotValue::F64(make_f64(84.0)?),
            SlotValue::F64(make_f64(2.0)?),
        )?;
        prop_assert_eq!(result, SlotValue::F64(make_f64(42.0)?));
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_division_by_zero_returns_nonfinite_float_not_division_by_zero()
    -> ExprResult<()> {
        let result = eval_binary_op(
            BinaryOp::Div,
            SlotValue::F64(make_f64(1.0)?),
            SlotValue::F64(make_f64(0.0)?),
        );
        let Err(ExprError::NonFiniteFloat) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected NonFiniteFloat for F64/0, not DivisionByZero".into(),
            });
        };
        Ok(())
    }

    #[test]
    fn zero_division_operand_matrix() -> TestCaseResult {
        // Kani 0.69 checks intermediate NaNs before finite() can reject
        // them. Exercise all signed zeros, including mixed-type promotion.
        let zero = [
            SlotValue::I64(0),
            SlotValue::F64(make_f64(0.0)?),
            SlotValue::F64(make_f64(-0.0)?),
        ];
        for left in zero {
            for right in zero {
                let result = eval_binary_op(BinaryOp::Div, left, right);
                match (left, right) {
                    (SlotValue::I64(_), SlotValue::I64(_)) => {
                        prop_assert!(matches!(result, Err(ExprError::DivisionByZero)));
                    }
                    _ => prop_assert!(matches!(result, Err(ExprError::NonFiniteFloat))),
                }
            }
        }
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_zero_divided_by_zero_returns_nonfinite_float() -> ExprResult<()> {
        let result = eval_binary_op(
            BinaryOp::Div,
            SlotValue::F64(make_f64(0.0)?),
            SlotValue::F64(make_f64(0.0)?),
        );
        let Err(ExprError::NonFiniteFloat) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected NonFiniteFloat for 0.0/0.0 (NaN)".into(),
            });
        };
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_produces_nonfinite_float_when_result_is_infinity() -> ExprResult<()> {
        let result = eval_binary_op(
            BinaryOp::Div,
            SlotValue::F64(make_f64(f64::MAX)?),
            SlotValue::F64(make_f64(f64::MIN_POSITIVE)?),
        );
        let Err(ExprError::NonFiniteFloat) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected NonFiniteFloat when result is Inf".into(),
            });
        };
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_addition_produces_nonfinite_float_when_result_is_infinity()
    -> ExprResult<()> {
        let result = eval_binary_op(
            BinaryOp::Add,
            SlotValue::F64(make_f64(f64::MAX)?),
            SlotValue::F64(make_f64(f64::MAX)?),
        );
        let Err(ExprError::NonFiniteFloat) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected NonFiniteFloat for MAX + MAX".into(),
            });
        };
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_subtraction_produces_nonfinite_float_when_result_is_negative_infinity()
    -> ExprResult<()> {
        let result = eval_binary_op(
            BinaryOp::Sub,
            SlotValue::F64(make_f64(f64::MIN)?),
            SlotValue::F64(make_f64(f64::MAX)?),
        );
        let Err(ExprError::NonFiniteFloat) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected NonFiniteFloat for MIN - MAX".into(),
            });
        };
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_multiplication_produces_nonfinite_float_when_result_is_infinity()
    -> ExprResult<()> {
        let result = eval_binary_op(
            BinaryOp::Mul,
            SlotValue::F64(make_f64(f64::MAX)?),
            SlotValue::F64(make_f64(2.0)?),
        );
        let Err(ExprError::NonFiniteFloat) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected NonFiniteFloat for MAX * 2.0".into(),
            });
        };
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_negation_returns_finite_value() -> TestCaseResult {
        let result = eval_unary_op(UnaryOp::Neg, SlotValue::F64(make_f64(42.0)?))?;
        prop_assert_eq!(result, SlotValue::F64(make_f64(-42.0)?));
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_negation_of_min_produces_max() -> TestCaseResult {
        let result = eval_unary_op(UnaryOp::Neg, SlotValue::F64(make_f64(f64::MIN)?))?;
        prop_assert_eq!(result, SlotValue::F64(make_f64(f64::MAX)?));
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_compares_greater_than() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::Gt,
            SlotValue::F64(make_f64(5.0)?),
            SlotValue::F64(make_f64(3.0)?),
        )?;
        prop_assert_eq!(result, SlotValue::Bool(true));
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_compares_greater_than_returns_false_when_less() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::Gt,
            SlotValue::F64(make_f64(3.0)?),
            SlotValue::F64(make_f64(5.0)?),
        )?;
        prop_assert_eq!(result, SlotValue::Bool(false));
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_compares_greater_than_or_equal_equal_case() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::Gte,
            SlotValue::F64(make_f64(5.0)?),
            SlotValue::F64(make_f64(5.0)?),
        )?;
        prop_assert_eq!(result, SlotValue::Bool(true));
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_compares_less_than() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::Lt,
            SlotValue::F64(make_f64(3.0)?),
            SlotValue::F64(make_f64(5.0)?),
        )?;
        prop_assert_eq!(result, SlotValue::Bool(true));
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_compares_less_than_returns_false_when_greater() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::Lt,
            SlotValue::F64(make_f64(5.0)?),
            SlotValue::F64(make_f64(3.0)?),
        )?;
        prop_assert_eq!(result, SlotValue::Bool(false));
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_compares_less_than_or_equal_equal_case() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::Lte,
            SlotValue::F64(make_f64(5.0)?),
            SlotValue::F64(make_f64(5.0)?),
        )?;
        prop_assert_eq!(result, SlotValue::Bool(true));
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_equality_with_equal_values() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::Eq,
            SlotValue::F64(make_f64(7.0)?),
            SlotValue::F64(make_f64(7.0)?),
        )?;
        prop_assert_eq!(result, SlotValue::Bool(true));
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_equality_with_unequal_values() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::Eq,
            SlotValue::F64(make_f64(7.0)?),
            SlotValue::F64(make_f64(8.0)?),
        )?;
        prop_assert_eq!(result, SlotValue::Bool(false));
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_inequality_with_unequal_values() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::NotEq,
            SlotValue::F64(make_f64(7.0)?),
            SlotValue::F64(make_f64(8.0)?),
        )?;
        prop_assert_eq!(result, SlotValue::Bool(true));
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_inequality_with_equal_values() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::NotEq,
            SlotValue::F64(make_f64(7.0)?),
            SlotValue::F64(make_f64(7.0)?),
        )?;
        prop_assert_eq!(result, SlotValue::Bool(false));
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_mixed_with_i64_in_add_promotes() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::Add,
            SlotValue::F64(make_f64(1.0)?),
            SlotValue::I64(2),
        )?;
        prop_assert_eq!(result, SlotValue::F64(make_f64(3.0)?));
        prop_assert_eq!(eval_binary_op(BinaryOp::Add, SlotValue::I64(2), SlotValue::F64(make_f64(1.0)?))?, SlotValue::F64(make_f64(3.0)?));
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_rejects_type_mismatch_with_bool_in_mul() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::Mul,
            SlotValue::F64(make_f64(3.0)?),
            SlotValue::Bool(true),
        );
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for F64 * Bool".into(),
            }.into());
        };
        prop_assert_eq!(expected, "number");
        prop_assert_eq!(found, "boolean");
        Ok(())
    }

    #[test]
    fn eval_binary_op_f64_rejects_null_in_subtraction() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::Sub,
            SlotValue::F64(make_f64(1.0)?),
            SlotValue::Null,
        );
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for F64 - Null".into(),
            }.into());
        };
        prop_assert_eq!(expected, "number");
        prop_assert_eq!(found, "null");
        Ok(())
    }

    #[test]
    fn eval_expr_program_f64_end_to_end_division_by_zero() -> ExprResult<()> {
        let tokens = crate::lexer::lex_expr("3.14 / 0.0")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants);
        let Err(ExprError::NonFiniteFloat) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected NonFiniteFloat for F64 / 0.0 end-to-end".into(),
            });
        };
        Ok(())
    }

    #[test]
    fn eval_expr_program_f64_end_to_end_addition() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("1.5 + 2.5")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants)?;
        prop_assert_eq!(result, SlotValue::F64(make_f64(4.0)?));
        Ok(())
    }

    #[test]
    fn eval_expr_program_f64_end_to_end_multiplication() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("6.0 * 7.0")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants)?;
        prop_assert_eq!(result, SlotValue::F64(make_f64(42.0)?));
        Ok(())
    }

    #[test]
    fn eval_expr_program_f64_complex_expression() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("2.0 + 3.0 * 4.0")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants)?;
        prop_assert_eq!(result, SlotValue::F64(make_f64(14.0)?));
        Ok(())
    }

    #[test]
    fn eval_expr_program_f64_division_yields_nonfinite_when_dividing_by_zero() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("1.0 / 0.0")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants);
        prop_assert!(
            matches!(result, Err(ExprError::NonFiniteFloat)),
            "F64/0.0 should return NonFiniteFloat, not DivisionByZero"
        );
        Ok(())
    }

    #[test]
    fn i64_division_by_zero_still_returns_division_by_zero_not_nonfinite_float() -> ExprResult<()> {
        let result = eval_binary_op(BinaryOp::Div, SlotValue::I64(10), SlotValue::I64(0));
        let Err(ExprError::DivisionByZero) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "I64/0 must return DivisionByZero, not NonFiniteFloat".into(),
            });
        };
        Ok(())
    }

    #[test]
    fn eval_expr_program_i64_division_by_zero_returns_division_by_zero() -> ExprResult<()> {
        let tokens = crate::lexer::lex_expr("10 / 0")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants);
        let Err(ExprError::DivisionByZero) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected DivisionByZero for I64/0".into(),
            });
        };
        Ok(())
    }

    #[test]
    fn f64_comparison_nan_yields_false() -> TestCaseResult {
        let nan = f64::NAN;
        let x = 1.0;

        prop_assert_eq!(nan < x, false, "NaN < x must be false per IEEE 754");
        prop_assert_eq!(nan > x, false, "NaN > x must be false per IEEE 754");
        prop_assert_ne!(nan, x, "NaN == x must be false per IEEE 754");
        prop_assert_eq!(nan <= x, false, "NaN <= x must be false per IEEE 754");
        prop_assert_eq!(nan >= x, false, "NaN >= x must be false per IEEE 754");
        prop_assert_ne!(
            nan, nan,
            "NaN != NaN must be true (NaN is not equal to itself)"
        );

        prop_assert_eq!(nan < 0.0, false, "NaN < 0.0 must be false");
        prop_assert_eq!(nan > 0.0, false, "NaN > 0.0 must be false");
        prop_assert_eq!(nan < f64::INFINITY, false, "NaN < Inf must be false");
        prop_assert_eq!(nan > f64::NEG_INFINITY, false, "NaN > -Inf must be false");
        prop_assert_ne!(nan, f64::MAX, "NaN == MAX must be false");
        prop_assert_ne!(nan, f64::MIN, "NaN == MIN must be false");
        Ok(())
    }



    #[test]
    fn and_returns_true_when_both_operands_are_true() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::And, SlotValue::Bool(true), SlotValue::Bool(true))?;
        prop_assert_eq!(result, SlotValue::Bool(true));
        Ok(())
    }


    #[test]
    fn and_returns_false_when_first_is_false_and_evaluates_right() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::And, SlotValue::Bool(false), SlotValue::I64(0));
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch since both operands evaluated".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "number");
        Ok(())
    }


    #[test]
    fn and_returns_false_when_first_is_true_and_second_is_false() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::And, SlotValue::Bool(true), SlotValue::Bool(false))?;
        prop_assert_eq!(result, SlotValue::Bool(false));
        Ok(())
    }


    #[test]
    fn or_returns_false_when_both_operands_are_false() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::Or, SlotValue::Bool(false), SlotValue::Bool(false))?;
        prop_assert_eq!(result, SlotValue::Bool(false));
        Ok(())
    }


    #[test]
    fn or_returns_true_when_first_is_true_and_evaluates_right() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::Or, SlotValue::Bool(true), SlotValue::I64(0));
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch since both operands evaluated".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "number");
        Ok(())
    }


    #[test]
    fn or_returns_true_when_first_is_false_and_second_is_true() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::Or, SlotValue::Bool(false), SlotValue::Bool(true))?;
        prop_assert_eq!(result, SlotValue::Bool(true));
        Ok(())
    }


    #[test]
    fn and_evaluates_both_operands_when_left_is_type_mismatch() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::And, SlotValue::I64(1), SlotValue::Bool(true));
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for I64".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "number");
        Ok(())
    }

    #[test]
    fn and_evaluates_both_operands_error_accumulation_i64_left_f64_right() -> TestCaseResult {
        let left = SlotValue::I64(1);
        let right = SlotValue::F64(FiniteF64::new(1.0)?);
        let result = eval_binary_op(BinaryOp::And, left, right);
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "number");
        Ok(())
    }


    #[test]
    fn or_evaluates_both_operands_when_left_is_type_mismatch() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::Or, SlotValue::Null, SlotValue::Bool(false));
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for Null".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "null");
        Ok(())
    }

    #[test]
    fn or_evaluates_both_operands_error_accumulation_null_left_f64_right() -> TestCaseResult {
        let left = SlotValue::Null;
        let right = SlotValue::F64(FiniteF64::new(1.0)?);
        let result = eval_binary_op(BinaryOp::Or, left, right);
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "null");
        Ok(())
    }


    #[test]
    fn and_false_false_returns_false() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::And,
            SlotValue::Bool(false),
            SlotValue::Bool(false),
        )?;
        prop_assert_eq!(result, SlotValue::Bool(false));
        Ok(())
    }

    #[test]
    fn and_false_true_returns_false() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::And, SlotValue::Bool(false), SlotValue::Bool(true))?;
        prop_assert_eq!(result, SlotValue::Bool(false));
        Ok(())
    }

    #[test]
    fn and_true_false_returns_false() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::And, SlotValue::Bool(true), SlotValue::Bool(false))?;
        prop_assert_eq!(result, SlotValue::Bool(false));
        Ok(())
    }

    #[test]
    fn and_true_true_returns_true() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::And, SlotValue::Bool(true), SlotValue::Bool(true))?;
        prop_assert_eq!(result, SlotValue::Bool(true));
        Ok(())
    }


    #[test]
    fn or_false_false_returns_false() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::Or, SlotValue::Bool(false), SlotValue::Bool(false))?;
        prop_assert_eq!(result, SlotValue::Bool(false));
        Ok(())
    }

    #[test]
    fn or_false_true_returns_true() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::Or, SlotValue::Bool(false), SlotValue::Bool(true))?;
        prop_assert_eq!(result, SlotValue::Bool(true));
        Ok(())
    }

    #[test]
    fn or_true_false_returns_true() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::Or, SlotValue::Bool(true), SlotValue::Bool(false))?;
        prop_assert_eq!(result, SlotValue::Bool(true));
        Ok(())
    }

    #[test]
    fn or_true_true_returns_true() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::Or, SlotValue::Bool(true), SlotValue::Bool(true))?;
        prop_assert_eq!(result, SlotValue::Bool(true));
        Ok(())
    }


    #[test]
    fn and_rejects_i64_i64() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::And, SlotValue::I64(1), SlotValue::I64(2));
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for i64 and i64".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "number");
        Ok(())
    }

    #[test]
    fn and_rejects_i64_bool() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::And, SlotValue::I64(1), SlotValue::Bool(true));
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for i64 and bool".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "number");
        Ok(())
    }

    #[test]
    fn and_rejects_bool_i64() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::And, SlotValue::Bool(true), SlotValue::I64(1));
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for bool and i64".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "number");
        Ok(())
    }

    #[test]
    fn or_rejects_null_bool() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::Or, SlotValue::Null, SlotValue::Bool(true));
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for null or bool".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "null");
        Ok(())
    }

    #[test]
    fn or_rejects_bool_null() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::Or, SlotValue::Bool(false), SlotValue::Null);
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for false or null".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "null");
        Ok(())
    }

    #[test]
    fn or_rejects_i64_i64() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::Or, SlotValue::I64(1), SlotValue::I64(2));
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for i64 or i64".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "number");
        Ok(())
    }

    #[test]
    fn or_rejects_f64_bool() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::Or,
            SlotValue::F64(FiniteF64::new(1.0)?),
            SlotValue::Bool(true),
        );
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for f64 or bool".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "number");
        Ok(())
    }

    #[test]
    fn and_rejects_null_null() -> TestCaseResult {
        let result = eval_binary_op(BinaryOp::And, SlotValue::Null, SlotValue::Null);
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for null and null".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "null");
        Ok(())
    }

    #[test]
    fn or_rejects_f64_f64() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::Or,
            SlotValue::F64(FiniteF64::new(1.0)?),
            SlotValue::F64(FiniteF64::new(2.0)?),
        );
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for f64 or f64".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "number");
        Ok(())
    }

    #[test]
    fn and_rejects_symbol_symbol() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::And,
            SlotValue::Symbol(vb_core::ids::SymbolId::new(1)),
            SlotValue::Symbol(vb_core::ids::SymbolId::new(2)),
        );
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for symbol and symbol".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "symbol");
        Ok(())
    }

    #[test]
    fn or_rejects_list_list() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::Or,
            SlotValue::List(vb_core::ids::ListId::new(1)),
            SlotValue::List(vb_core::ids::ListId::new(2)),
        );
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for list or list".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "list");
        Ok(())
    }

    #[test]
    fn and_rejects_object_object() -> TestCaseResult {
        let result = eval_binary_op(
            BinaryOp::And,
            SlotValue::Object(vb_core::ids::ObjectId::new(1)),
            SlotValue::Object(vb_core::ids::ObjectId::new(2)),
        );
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for object and object".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "object");
        Ok(())
    }


    #[test]
    fn integration_and_true_true() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("true and true")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants)?;
        prop_assert_eq!(result, SlotValue::Bool(true));
        Ok(())
    }

    #[test]
    fn integration_and_false_any() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("false and 1")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants);
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for non-bool right operand".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "number");
        Ok(())
    }

    #[test]
    fn integration_or_true_any() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("true or 1")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants);
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for non-bool right operand".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "number");
        Ok(())
    }

    #[test]
    fn integration_or_false_false() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("false or false")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants)?;
        prop_assert_eq!(result, SlotValue::Bool(false));
        Ok(())
    }

    #[test]
    fn integration_and_type_mismatch_left_i64() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("1 and true")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants);
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for 1 and true".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "number");
        Ok(())
    }

    #[test]
    fn integration_or_type_mismatch_left_null() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("null or true")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants);
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for null or true".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "null");
        Ok(())
    }

    #[test]
    fn integration_and_both_type_mismatch() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("1 and 2")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants);
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for 1 and 2".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "number");
        Ok(())
    }

    #[test]
    fn integration_or_both_type_mismatch() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("1 or 2")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants);
        let Err(ExprError::TypeMismatch { expected, found }) = result else {
            return Err(ExprError::UnexpectedToken {
                token: "expected TypeMismatch for 1 or 2".into(),
            }.into());
        };
        prop_assert_eq!(expected, "boolean");
        prop_assert_eq!(found, "number");
        Ok(())
    }


    #[test]
    fn integration_chained_and() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("true and true and true")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants)?;
        prop_assert_eq!(result, SlotValue::Bool(true));
        Ok(())
    }

    #[test]
    fn integration_chained_or() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("false or false or true")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants)?;
        prop_assert_eq!(result, SlotValue::Bool(true));
        Ok(())
    }

    #[test]
    fn integration_mixed_and_or() -> TestCaseResult {
        let tokens = crate::lexer::lex_expr("(true and false) or true")?;
        let ast = crate::parser::parse_expr(&tokens)?;
        let mut constants = Vec::new();
        let program = crate::bytecode::compile_expr_with_pool(&ast, &mut constants)?;
        let result = eval_expr_program(&program, &[], &constants)?;
        prop_assert_eq!(result, SlotValue::Bool(true));
        Ok(())
    }


    proptest! {
        #[test]
        fn proptest_and_is_commutative_for_bools(a: bool, b: bool) {
            let left = SlotValue::Bool(a);
            let right = SlotValue::Bool(b);
            let result_ab = eval_binary_op(BinaryOp::And, left, right)?;
            let result_ba = eval_binary_op(BinaryOp::And, right, left)?;
            prop_assert_eq!(result_ab, result_ba);
        }
    }

    proptest! {
        #[test]
        fn proptest_or_is_commutative_for_bools(a: bool, b: bool) {
            let left = SlotValue::Bool(a);
            let right = SlotValue::Bool(b);
            let result_ab = eval_binary_op(BinaryOp::Or, left, right)?;
            let result_ba = eval_binary_op(BinaryOp::Or, right, left)?;
            prop_assert_eq!(result_ab, result_ba);
        }
    }

    #[test]
    fn proptest_and_false_left_always_false() -> TestCaseResult {
        let left = SlotValue::Bool(false);
        let result = eval_binary_op(BinaryOp::And, left, SlotValue::Bool(true))?;
        prop_assert_eq!(result, SlotValue::Bool(false));

        let result2 = eval_binary_op(BinaryOp::And, left, SlotValue::I64(0));
        prop_assert!(matches!(result2, Err(ExprError::TypeMismatch { .. })), "expected TypeMismatch");

        let result3 = eval_binary_op(BinaryOp::And, left, SlotValue::Null);
        prop_assert!(matches!(result3, Err(ExprError::TypeMismatch { .. })), "expected TypeMismatch");
        Ok(())
    }

    #[test]
    fn proptest_or_true_left_always_true() -> TestCaseResult {
        let left = SlotValue::Bool(true);
        let result = eval_binary_op(BinaryOp::Or, left, SlotValue::Bool(false))?;
        prop_assert_eq!(result, SlotValue::Bool(true));

        let result2 = eval_binary_op(BinaryOp::Or, left, SlotValue::I64(0));
        prop_assert!(matches!(result2, Err(ExprError::TypeMismatch { .. })), "expected TypeMismatch");

        let result3 = eval_binary_op(BinaryOp::Or, left, SlotValue::Null);
        prop_assert!(matches!(result3, Err(ExprError::TypeMismatch { .. })), "expected TypeMismatch");
        Ok(())
    }

    #[test]
    fn proptest_and_requires_both_bools() -> TestCaseResult {
        let non_bools = [
            SlotValue::I64(1),
            SlotValue::F64(FiniteF64::new(1.0)?),
            SlotValue::Null,
            SlotValue::Symbol(vb_core::ids::SymbolId::new(1)),
        ];

        for left in &non_bools {
            let result = eval_binary_op(BinaryOp::And, *left, SlotValue::Bool(true));
            prop_assert!(
                matches!(result, Err(ExprError::TypeMismatch { .. })),
                "AND with non-bool left should be TypeMismatch"
            );
        }

        for right in &non_bools {
            let result = eval_binary_op(BinaryOp::And, SlotValue::Bool(true), *right);
            prop_assert!(
                matches!(result, Err(ExprError::TypeMismatch { .. })),
                "AND with non-bool right should be TypeMismatch"
            );
        }
        Ok(())
    }

    #[test]
    fn proptest_or_requires_both_bools() -> TestCaseResult {
        let non_bools = [
            SlotValue::I64(1),
            SlotValue::F64(FiniteF64::new(1.0)?),
            SlotValue::Null,
            SlotValue::Symbol(vb_core::ids::SymbolId::new(1)),
        ];

        for left in &non_bools {
            let result = eval_binary_op(BinaryOp::Or, *left, SlotValue::Bool(true));
            prop_assert!(
                matches!(result, Err(ExprError::TypeMismatch { .. })),
                "OR with non-bool left should be TypeMismatch"
            );
        }

        for right in &non_bools {
            let result = eval_binary_op(BinaryOp::Or, SlotValue::Bool(false), *right);
            prop_assert!(
                matches!(result, Err(ExprError::TypeMismatch { .. })),
                "OR with non-bool right should be TypeMismatch"
            );
        }
        Ok(())
    }
