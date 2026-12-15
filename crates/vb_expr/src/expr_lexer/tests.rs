#![forbid(unsafe_code)]

#[allow(unused_imports)]
use crate::ExprError;
#[allow(unused_imports)]
use crate::lexer::{
    BinaryOp, LiteralToken, SpannedToken, Token, TokenSpan, UnaryOp, lex_expr, lex_expr_spanned,
};
use proptest::prop_assert_eq;
use proptest::test_runner::TestCaseResult;

mod adversarial;

#[test]
fn lexes_integer_literal() -> TestCaseResult {
    let tokens = lex_expr("42")?;
    let expected = vec![Token::Literal(LiteralToken::I64(42)), Token::End];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_boolean_and_null_literals() -> TestCaseResult {
    let tokens = lex_expr("true false null")?;
    let expected = vec![
        Token::Literal(LiteralToken::Bool(true)),
        Token::Literal(LiteralToken::Bool(false)),
        Token::Literal(LiteralToken::Null),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_string_literal() -> TestCaseResult {
    let tokens = lex_expr("\"hello\"")?;
    let expected = vec![
        Token::Literal(LiteralToken::Text(Box::from("hello"))),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_reference() -> TestCaseResult {
    let tokens = lex_expr("$input.value")?;
    let expected = vec![Token::Reference(Box::from("$input.value")), Token::End];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_operators() -> TestCaseResult {
    let tokens = lex_expr("+ - * / == != < <= > >=")?;
    let expected = vec![
        Token::Operator(BinaryOp::Add),
        Token::Operator(BinaryOp::Sub),
        Token::Operator(BinaryOp::Mul),
        Token::Operator(BinaryOp::Div),
        Token::Operator(BinaryOp::Eq),
        Token::Operator(BinaryOp::NotEq),
        Token::Operator(BinaryOp::Lt),
        Token::Operator(BinaryOp::Lte),
        Token::Operator(BinaryOp::Gt),
        Token::Operator(BinaryOp::Gte),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_keywords() -> TestCaseResult {
    let tokens = lex_expr("and or not")?;
    let expected = vec![
        Token::Operator(BinaryOp::And),
        Token::Operator(BinaryOp::Or),
        Token::Unary(UnaryOp::Not),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_helper_identifiers() -> TestCaseResult {
    let tokens = lex_expr("contains starts_with")?;
    let expected = vec![
        Token::Identifier(Box::from("contains")),
        Token::Identifier(Box::from("starts_with")),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_spanned_preserves_exact_byte_spans() -> TestCaseResult {
    let tokens = lex_expr_spanned("$foo + 12")?;
    let expected = vec![
        SpannedToken {
            token: Token::Reference(Box::from("$foo")),
            span: TokenSpan { start: 0, end: 4 },
        },
        SpannedToken {
            token: Token::Operator(BinaryOp::Add),
            span: TokenSpan { start: 5, end: 6 },
        },
        SpannedToken {
            token: Token::Literal(LiteralToken::I64(12)),
            span: TokenSpan { start: 7, end: 9 },
        },
        SpannedToken {
            token: Token::End,
            span: TokenSpan { start: 9, end: 9 },
        },
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_accepts_max_tokens_plus_end_sentinel() -> TestCaseResult {
    let source = "1 ".repeat(crate::lexer::MAX_TOKENS);
    let tokens = lex_expr(&source)?;
    let last = tokens.last().ok_or(ExprError::UnexpectedEof)?;
    prop_assert_eq!(tokens.len(), crate::lexer::MAX_TOKENS.saturating_add(1));
    prop_assert_eq!(last, &Token::End);
    Ok(())
}

#[test]
fn rejects_token_limit() {
    let source = "1 + ".repeat(crate::lexer::MAX_TOKENS);
    let result = lex_expr(&source);
    assert!(matches!(result, Err(ExprError::ExpressionTooLong { .. })));
}

#[test]
fn rejects_exactly_one_token_over_limit() {
    let over = crate::lexer::MAX_TOKENS.saturating_add(1);
    let source = "1 ".repeat(over);
    let result = lex_expr(&source);
    assert!(
        matches!(
            result,
            Err(ExprError::ExpressionTooLong { len, max })
            if len == over && max == crate::lexer::MAX_TOKENS
        ),
        "exactly MAX_TOKENS+1 content tokens must be rejected with exact len/max"
    );
}

#[test]
fn rejects_source_length_limit() {
    let source = "1".repeat(crate::lexer::MAX_SOURCE_BYTES.saturating_add(1));
    let result = lex_expr(&source);
    assert!(matches!(result, Err(ExprError::ExpressionTooLong { .. })));
}

#[test]
fn rejects_unterminated_string() {
    let result = lex_expr("\"unterminated");
    assert!(matches!(result, Err(ExprError::UnterminatedString)));
}

#[test]
fn lone_dollar_produces_dollar_token() -> TestCaseResult {
    let tokens = lex_expr("$")?;
    let expected = vec![Token::Dollar, Token::End];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn rejects_unexpected_character() {
    let result = lex_expr("@");
    assert!(matches!(result, Err(ExprError::UnexpectedChar { ch: '@' })));
}
#[test]
fn lex_expr_tokenizes_addition_expression() -> TestCaseResult {
    let tokens = lex_expr("3 + 5")?;
    let expected = vec![
        Token::Literal(LiteralToken::I64(3)),
        Token::Operator(BinaryOp::Add),
        Token::Literal(LiteralToken::I64(5)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_tokenizes_subtraction_expression() -> TestCaseResult {
    let tokens = lex_expr("10 - 4")?;
    let expected = vec![
        Token::Literal(LiteralToken::I64(10)),
        Token::Operator(BinaryOp::Sub),
        Token::Literal(LiteralToken::I64(4)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_tokenizes_multiplication_expression() -> TestCaseResult {
    let tokens = lex_expr("6 * 7")?;
    let expected = vec![
        Token::Literal(LiteralToken::I64(6)),
        Token::Operator(BinaryOp::Mul),
        Token::Literal(LiteralToken::I64(7)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_tokenizes_division_expression() -> TestCaseResult {
    let tokens = lex_expr("20 / 4")?;
    let expected = vec![
        Token::Literal(LiteralToken::I64(20)),
        Token::Operator(BinaryOp::Div),
        Token::Literal(LiteralToken::I64(4)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_tokenizes_parenthesized_expression() -> TestCaseResult {
    let tokens = lex_expr("(1 + 2)")?;
    let expected = vec![
        Token::LParen,
        Token::Literal(LiteralToken::I64(1)),
        Token::Operator(BinaryOp::Add),
        Token::Literal(LiteralToken::I64(2)),
        Token::RParen,
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_tokenizes_string_literal() -> TestCaseResult {
    let tokens = lex_expr("\"hello world\"")?;
    let expected = vec![
        Token::Literal(LiteralToken::Text(Box::from("hello world"))),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_tokenizes_variable_reference() -> TestCaseResult {
    let tokens = lex_expr("$my_var")?;
    let expected = vec![Token::Reference(Box::from("$my_var")), Token::End];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_tokenizes_boolean_literals() -> TestCaseResult {
    let tokens = lex_expr("true false")?;
    let expected = vec![
        Token::Literal(LiteralToken::Bool(true)),
        Token::Literal(LiteralToken::Bool(false)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_returns_error_for_unrecognized_character() -> TestCaseResult {
    let result = lex_expr("#");
    let Err(ExprError::UnexpectedChar { ch }) = result else {
        return Err(crate::ExprError::UnexpectedToken {
            token: "expected UnexpectedChar".into(),
        }
        .into());
    };
    prop_assert_eq!(ch, '#');
    Ok(())
}

#[test]
fn lex_expr_tokenizes_comparison_operators() -> TestCaseResult {
    let tokens = lex_expr("== != < <= > >=")?;
    let expected = vec![
        Token::Operator(BinaryOp::Eq),
        Token::Operator(BinaryOp::NotEq),
        Token::Operator(BinaryOp::Lt),
        Token::Operator(BinaryOp::Lte),
        Token::Operator(BinaryOp::Gt),
        Token::Operator(BinaryOp::Gte),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_tokenizes_null_literal() -> TestCaseResult {
    let tokens = lex_expr("null")?;
    let expected = vec![Token::Literal(LiteralToken::Null), Token::End];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_tokenizes_not_keyword() -> TestCaseResult {
    let tokens = lex_expr("not")?;
    let expected = vec![Token::Unary(UnaryOp::Not), Token::End];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_float_literal() -> TestCaseResult {
    let tokens = lex_expr("3.14")?;
    let expected = vec![
        Token::Literal(LiteralToken::F64(vb_core::FiniteF64::new(314.0 / 100.0)?)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_float_literal_with_leading_zero() -> TestCaseResult {
    let tokens = lex_expr("0.5")?;
    let expected = vec![
        Token::Literal(LiteralToken::F64(vb_core::FiniteF64::new(0.5)?)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_float_literal_large_value() -> TestCaseResult {
    let tokens = lex_expr("123.456")?;
    let expected = vec![
        Token::Literal(LiteralToken::F64(vb_core::FiniteF64::new(123.456)?)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_float_literal_in_expression() -> TestCaseResult {
    let tokens = lex_expr("1.5 + 2.5")?;
    let expected = vec![
        Token::Literal(LiteralToken::F64(vb_core::FiniteF64::new(1.5)?)),
        Token::Operator(BinaryOp::Add),
        Token::Literal(LiteralToken::F64(vb_core::FiniteF64::new(2.5)?)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_comma_token_between_integers() -> TestCaseResult {
    let tokens = lex_expr("1, 2")?;
    let expected = vec![
        Token::Literal(LiteralToken::I64(1)),
        Token::Comma,
        Token::Literal(LiteralToken::I64(2)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_comma_separated_multiple_values() -> TestCaseResult {
    let tokens = lex_expr("1, 2, 3")?;
    let expected = vec![
        Token::Literal(LiteralToken::I64(1)),
        Token::Comma,
        Token::Literal(LiteralToken::I64(2)),
        Token::Comma,
        Token::Literal(LiteralToken::I64(3)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_lparen_token_alone() -> TestCaseResult {
    let tokens = lex_expr("(")?;
    let expected = vec![Token::LParen, Token::End];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_rparen_token_alone() -> TestCaseResult {
    let tokens = lex_expr(")")?;
    let expected = vec![Token::RParen, Token::End];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_integer_zero() -> TestCaseResult {
    let tokens = lex_expr("0")?;
    let expected = vec![Token::Literal(LiteralToken::I64(0)), Token::End];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_integer_with_leading_zeros() -> TestCaseResult {
    let tokens = lex_expr("00042")?;
    let expected = vec![Token::Literal(LiteralToken::I64(42)), Token::End];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_negative_integer_as_minus_operator_then_integer() -> TestCaseResult {
    let tokens = lex_expr("-5")?;
    let expected = vec![
        Token::Operator(BinaryOp::Sub),
        Token::Literal(LiteralToken::I64(5)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_float_zero_point_zero() -> TestCaseResult {
    let tokens = lex_expr("0.0")?;
    let expected = vec![
        Token::Literal(LiteralToken::F64(vb_core::FiniteF64::new(0.0)?)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_empty_string_literal() -> TestCaseResult {
    let tokens = lex_expr("\"\"")?;
    let expected = vec![
        Token::Literal(LiteralToken::Text(Box::from(""))),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_string_literal_with_special_characters_inside() -> TestCaseResult {
    let tokens = lex_expr("\"hello, world! $ref @test\"")?;
    let expected = vec![
        Token::Literal(LiteralToken::Text(Box::from("hello, world! $ref @test"))),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_single_char_identifier() -> TestCaseResult {
    let tokens = lex_expr("x")?;
    let expected = vec![Token::Identifier(Box::from("x")), Token::End];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_identifier_with_numbers() -> TestCaseResult {
    let tokens = lex_expr("abc123def")?;
    let expected = vec![Token::Identifier(Box::from("abc123def")), Token::End];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_identifier_starting_with_underscore() -> TestCaseResult {
    let tokens = lex_expr("_private")?;
    let expected = vec![Token::Identifier(Box::from("_private")), Token::End];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_identifier_that_looks_like_keyword() -> TestCaseResult {
    let tokens = lex_expr("truex falsely nullify android oracle noted")?;
    let expected = vec![
        Token::Identifier(Box::from("truex")),
        Token::Identifier(Box::from("falsely")),
        Token::Identifier(Box::from("nullify")),
        Token::Identifier(Box::from("android")),
        Token::Identifier(Box::from("oracle")),
        Token::Identifier(Box::from("noted")),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_not_keyword_before_boolean() -> TestCaseResult {
    let tokens = lex_expr("not true")?;
    let expected = vec![
        Token::Unary(UnaryOp::Not),
        Token::Literal(LiteralToken::Bool(true)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_and_in_boolean_expression() -> TestCaseResult {
    let tokens = lex_expr("true and false")?;
    let expected = vec![
        Token::Literal(LiteralToken::Bool(true)),
        Token::Operator(BinaryOp::And),
        Token::Literal(LiteralToken::Bool(false)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_or_in_boolean_expression() -> TestCaseResult {
    let tokens = lex_expr("true or false")?;
    let expected = vec![
        Token::Literal(LiteralToken::Bool(true)),
        Token::Operator(BinaryOp::Or),
        Token::Literal(LiteralToken::Bool(false)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_dollar_token_between_integers() -> TestCaseResult {
    let tokens = lex_expr("1 $ 2")?;
    let expected = vec![
        Token::Literal(LiteralToken::I64(1)),
        Token::Dollar,
        Token::Literal(LiteralToken::I64(2)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_dollar_followed_by_operator() -> TestCaseResult {
    let tokens = lex_expr("$ + 1")?;
    let expected = vec![
        Token::Dollar,
        Token::Operator(BinaryOp::Add),
        Token::Literal(LiteralToken::I64(1)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_reference_single_letter() -> TestCaseResult {
    let tokens = lex_expr("$x")?;
    let expected = vec![Token::Reference(Box::from("$x")), Token::End];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_reference_with_underscores_and_numbers() -> TestCaseResult {
    let tokens = lex_expr("$my_var_123")?;
    let expected = vec![Token::Reference(Box::from("$my_var_123")), Token::End];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_reference_with_multiple_dots() -> TestCaseResult {
    let tokens = lex_expr("$a.b.c.d")?;
    let expected = vec![Token::Reference(Box::from("$a.b.c.d")), Token::End];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_complex_expression_with_nesting() -> TestCaseResult {
    let tokens = lex_expr("$x > 0 and (y < 10 or not z)")?;
    let expected = vec![
        Token::Reference(Box::from("$x")),
        Token::Operator(BinaryOp::Gt),
        Token::Literal(LiteralToken::I64(0)),
        Token::Operator(BinaryOp::And),
        Token::LParen,
        Token::Identifier(Box::from("y")),
        Token::Operator(BinaryOp::Lt),
        Token::Literal(LiteralToken::I64(10)),
        Token::Operator(BinaryOp::Or),
        Token::Unary(UnaryOp::Not),
        Token::Identifier(Box::from("z")),
        Token::RParen,
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lexes_operators_without_whitespace() -> TestCaseResult {
    let tokens = lex_expr("1+2")?;
    let expected = vec![
        Token::Literal(LiteralToken::I64(1)),
        Token::Operator(BinaryOp::Add),
        Token::Literal(LiteralToken::I64(2)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_spanned_end_token_has_zero_width_span() -> TestCaseResult {
    let tokens = lex_expr_spanned("42")?;
    let end = tokens.last().ok_or(ExprError::UnexpectedEof)?;
    prop_assert_eq!(&end.token, &Token::End);
    prop_assert_eq!(end.span.start, end.span.end);
    prop_assert_eq!(end.span.start, 2);
    Ok(())
}

#[test]
fn lex_expr_spanned_covers_multiple_token_spans() -> TestCaseResult {
    let tokens = lex_expr_spanned("1 + 2")?;
    let expected = vec![
        SpannedToken {
            token: Token::Literal(LiteralToken::I64(1)),
            span: TokenSpan { start: 0, end: 1 },
        },
        SpannedToken {
            token: Token::Operator(BinaryOp::Add),
            span: TokenSpan { start: 2, end: 3 },
        },
        SpannedToken {
            token: Token::Literal(LiteralToken::I64(2)),
            span: TokenSpan { start: 4, end: 5 },
        },
        SpannedToken {
            token: Token::End,
            span: TokenSpan { start: 5, end: 5 },
        },
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}
