#![forbid(unsafe_code)]
#![allow(dead_code, unused_imports)]

use crate::ExprError;
use crate::lexer::{SpannedToken, Token, TokenSpan, lex_expr};
use proptest::prop_assert;
use proptest::prop_assert_eq;
use proptest::test_runner::TestCaseResult;

#[test]
fn lex_expr_rejects_empty_string_as_only_end_token() -> TestCaseResult {
    let tokens = lex_expr("")?;
    prop_assert_eq!(
        tokens.len(),
        1,
        "empty input should produce exactly one End token"
    );
    prop_assert_eq!(tokens.first(), Some(&Token::End));
    Ok(())
}

#[test]
fn lex_expr_rejects_whitespace_only_input_as_only_end_token() -> TestCaseResult {
    let tokens = lex_expr("   \t\n  ")?;
    prop_assert_eq!(
        tokens.len(),
        1,
        "whitespace-only input should produce exactly one End token"
    );
    prop_assert_eq!(tokens.first(), Some(&Token::End));
    Ok(())
}

#[test]
fn lex_expr_rejects_unexpected_unicode_character() -> TestCaseResult {
    let result = lex_expr("\u{00F7}");
    let Err(ExprError::UnexpectedChar { ch }) = result else {
        return Err(crate::ExprError::UnexpectedToken {
            token: "expected UnexpectedChar for unicode division sign".into(),
        }
        .into());
    };
    prop_assert_eq!(ch, '\u{00F7}');
    Ok(())
}

#[test]
fn lex_expr_rejects_unexpected_at_sign() -> TestCaseResult {
    let result = lex_expr("@");
    let Err(ExprError::UnexpectedChar { ch }) = result else {
        return Err(crate::ExprError::UnexpectedToken {
            token: "expected UnexpectedChar for @".into(),
        }
        .into());
    };
    prop_assert_eq!(ch, '@');
    Ok(())
}

#[test]
fn lex_expr_handles_max_i64_literal() -> TestCaseResult {
    let tokens = lex_expr("9223372036854775807")?;
    let expected = vec![
        Token::Literal(crate::lexer::LiteralToken::I64(i64::MAX)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_rejects_i64_overflow_literal() -> TestCaseResult {
    let result = lex_expr("9223372036854775808");
    prop_assert!(
        matches!(result, Err(ExprError::IntegerOutOfRange)),
        "expected IntegerOutOfRange for value exceeding i64::MAX"
    );
    Ok(())
}

#[test]
fn lex_expr_tokenizes_deeply_nested_parentheses() -> TestCaseResult {
    let tokens = lex_expr("((((1))))")?;
    prop_assert_eq!(tokens.first(), Some(&Token::LParen));
    prop_assert_eq!(tokens.last(), Some(&Token::End));
    let rparen_count = tokens.iter().filter(|t| matches!(t, Token::RParen)).count();
    prop_assert_eq!(rparen_count, 4);
    Ok(())
}

#[test]
fn lex_expr_lone_dollar_after_whitespace_is_dollar_token() -> TestCaseResult {
    let tokens = lex_expr("$ + 1")?;
    prop_assert_eq!(tokens.first(), Some(&Token::Dollar));
    Ok(())
}

#[test]
fn lex_expr_rejects_bare_exclamation_mark() -> TestCaseResult {
    let result = lex_expr("!");
    let Err(ExprError::UnexpectedChar { ch }) = result else {
        return Err(crate::ExprError::UnexpectedToken {
            token: "expected UnexpectedChar for bare !".into(),
        }
        .into());
    };
    prop_assert_eq!(ch, '!');
    Ok(())
}

#[test]
fn lex_expr_rejects_bare_equals_sign() -> TestCaseResult {
    let result = lex_expr("=");
    let Err(ExprError::UnexpectedChar { ch }) = result else {
        return Err(crate::ExprError::UnexpectedToken {
            token: "expected UnexpectedChar for bare =".into(),
        }
        .into());
    };
    prop_assert_eq!(ch, '=');
    Ok(())
}

#[test]
fn lex_expr_handles_string_with_spaces() -> TestCaseResult {
    let tokens = lex_expr("\"a b c\"")?;
    let expected = vec![
        Token::Literal(crate::lexer::LiteralToken::Text(Box::from("a b c"))),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_rejects_unterminated_string_immediately() -> TestCaseResult {
    let result = lex_expr("\"");
    prop_assert!(matches!(result, Err(ExprError::UnterminatedString)));
    Ok(())
}

#[test]
fn lex_expr_reference_with_dots_allows_path_access() -> TestCaseResult {
    let tokens = lex_expr("$input.field1.field2.field3")?;
    let expected = vec![
        Token::Reference(Box::from("$input.field1.field2.field3")),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn blackhat_lx_001_integer_overflow_rejected() -> TestCaseResult {
    let r = lex_expr("9223372036854775808");
    prop_assert!(
        matches!(r, Err(ExprError::IntegerOutOfRange)),
        "BH-LX-001: value exceeding i64::MAX must be rejected"
    );
    Ok(())
}

#[test]
fn blackhat_lx_002_unterminated_string_rejected() -> TestCaseResult {
    let r = lex_expr("\"unterminated string without closing quote");
    prop_assert!(
        matches!(r, Err(ExprError::UnterminatedString)),
        "BH-LX-002: unterminated string must be rejected"
    );
    Ok(())
}

#[test]
fn blackhat_lx_003_unexpected_chars_rejected() -> TestCaseResult {
    for ch in ['@', '#', '^', '~', '`', '\u{00F7}'] {
        let r = lex_expr(&ch.to_string());
        prop_assert!(
            matches!(r, Err(ExprError::UnexpectedChar { .. })),
            "BH-LX-003: character '{ch}' should be UnexpectedChar"
        );
    }
    Ok(())
}

#[test]
fn blackhat_lx_004_source_length_boundary_accepted() -> TestCaseResult {
    let source = "1 ".repeat(255);
    let r = lex_expr(source.trim_end());
    prop_assert!(
        r.is_ok(),
        "BH-LX-004: source within limits should be accepted"
    );
    Ok(())
}

#[test]
fn blackhat_lx_005_source_length_one_over_rejected() -> TestCaseResult {
    let source = "1".repeat(crate::lexer::MAX_SOURCE_BYTES.saturating_add(1));
    let r = lex_expr(&source);
    prop_assert!(
        matches!(r, Err(ExprError::ExpressionTooLong { .. })),
        "BH-LX-005: source one byte over limit should be rejected"
    );
    Ok(())
}

#[test]
fn blackhat_lx_006_lone_dollar_no_crash() -> TestCaseResult {
    let tokens = lex_expr("$")?;
    prop_assert_eq!(tokens.first(), Some(&Token::Dollar));
    prop_assert_eq!(tokens.get(1), Some(&Token::End));
    Ok(())
}

#[test]
fn blackhat_lx_007_bare_equals_rejected() -> TestCaseResult {
    let r = lex_expr("=");
    prop_assert!(
        matches!(r, Err(ExprError::UnexpectedChar { ch: '=' })),
        "BH-LX-007: bare '=' should be UnexpectedChar"
    );
    Ok(())
}

#[test]
fn blackhat_lx_008_bare_exclamation_rejected() -> TestCaseResult {
    let r = lex_expr("!");
    prop_assert!(
        matches!(r, Err(ExprError::UnexpectedChar { ch: '!' })),
        "BH-LX-008: bare '!' should be UnexpectedChar"
    );
    Ok(())
}

#[test]
fn blackhat_lx_009_i64_max_accepted() -> TestCaseResult {
    let tokens = lex_expr("9223372036854775807")?;
    prop_assert_eq!(
        tokens.first(),
        Some(&Token::Literal(crate::lexer::LiteralToken::I64(i64::MAX)))
    );
    Ok(())
}

#[test]
fn blackhat_lx_010_negative_literal_is_unary_op() -> TestCaseResult {
    let tokens = lex_expr("-5")?;
    prop_assert_eq!(
        tokens.first(),
        Some(&Token::Operator(crate::lexer::BinaryOp::Sub))
    );
    prop_assert_eq!(
        tokens.get(1),
        Some(&Token::Literal(crate::lexer::LiteralToken::I64(5)))
    );
    Ok(())
}

#[test]
fn lex_expr_rejects_punctuation_characters() -> TestCaseResult {
    let punct: &[char] = &[
        '%', '&', '{', '}', '[', ']', ';', ':', '\\', '|', '?', '~', '`', '^',
    ];
    for ch in punct {
        let result = lex_expr(&ch.to_string());
        prop_assert!(
            matches!(result, Err(ExprError::UnexpectedChar { .. })),
            "character '{ch}' should be rejected as UnexpectedChar"
        );
    }
    Ok(())
}

#[test]
fn lex_expr_rejects_cjk_character() -> TestCaseResult {
    let result = lex_expr("\u{4E2D}");
    let Err(ExprError::UnexpectedChar { ch }) = result else {
        return Err(crate::ExprError::UnexpectedToken {
            token: "expected UnexpectedChar for CJK".into(),
        }
        .into());
    };
    prop_assert_eq!(ch, '\u{4E2D}');
    Ok(())
}

#[test]
fn lex_expr_rejects_emoji_character() -> TestCaseResult {
    let result = lex_expr("\u{1F600}");
    let Err(ExprError::UnexpectedChar { ch }) = result else {
        return Err(crate::ExprError::UnexpectedToken {
            token: "expected UnexpectedChar for emoji".into(),
        }
        .into());
    };
    prop_assert_eq!(ch, '\u{1F600}');
    Ok(())
}

#[test]
fn lex_expr_accepts_source_exactly_at_byte_limit() -> TestCaseResult {
    let ident = "a".repeat(crate::lexer::MAX_SOURCE_BYTES);
    let tokens = lex_expr(&ident)?;
    prop_assert_eq!(tokens.len(), 2);
    prop_assert!(matches!(tokens.first(), Some(Token::Identifier(_))));
    prop_assert_eq!(tokens.last(), Some(&Token::End));
    Ok(())
}

#[test]
fn lex_expr_accepts_max_length_string_literal() -> TestCaseResult {
    let inner_len = crate::lexer::MAX_SOURCE_BYTES.saturating_sub(2);
    let inner = "x".repeat(inner_len);
    let source = format!("\"{}\"", inner);
    let tokens = lex_expr(&source)?;
    prop_assert!(matches!(
        tokens.first(),
        Some(Token::Literal(crate::lexer::LiteralToken::Text(_)))
    ));
    prop_assert_eq!(tokens.get(1), Some(&Token::End));
    Ok(())
}

#[test]
fn lex_expr_handles_string_with_numeric_content() -> TestCaseResult {
    let tokens = lex_expr("\"42\"")?;
    let expected = vec![
        Token::Literal(crate::lexer::LiteralToken::Text(Box::from("42"))),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_handles_mixed_operators_without_whitespace() -> TestCaseResult {
    let tokens = lex_expr("1+2*3")?;
    let expected = vec![
        Token::Literal(crate::lexer::LiteralToken::I64(1)),
        Token::Operator(crate::lexer::BinaryOp::Add),
        Token::Literal(crate::lexer::LiteralToken::I64(2)),
        Token::Operator(crate::lexer::BinaryOp::Mul),
        Token::Literal(crate::lexer::LiteralToken::I64(3)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_handles_references_adjacent_to_operators() -> TestCaseResult {
    let tokens = lex_expr("$a+$b")?;
    let expected = vec![
        Token::Reference(Box::from("$a")),
        Token::Operator(crate::lexer::BinaryOp::Add),
        Token::Reference(Box::from("$b")),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_handles_dollar_followed_by_number_is_reference() -> TestCaseResult {
    let tokens = lex_expr("$1")?;
    let expected = vec![Token::Reference(Box::from("$1")), Token::End];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_handles_consecutive_minus_tokens() -> TestCaseResult {
    let tokens = lex_expr("1 - - 5")?;
    let expected = vec![
        Token::Literal(crate::lexer::LiteralToken::I64(1)),
        Token::Operator(crate::lexer::BinaryOp::Sub),
        Token::Operator(crate::lexer::BinaryOp::Sub),
        Token::Literal(crate::lexer::LiteralToken::I64(5)),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_rejects_i64_min_positive_magnitude() -> TestCaseResult {
    let result = lex_expr("9223372036854775808");
    prop_assert!(
        matches!(result, Err(ExprError::IntegerOutOfRange)),
        "positive magnitude of i64::MIN exceeds i64::MAX"
    );
    Ok(())
}

#[test]
fn lex_expr_handles_underscore_only_identifier() -> TestCaseResult {
    let tokens = lex_expr("___")?;
    let expected = vec![Token::Identifier(Box::from("___")), Token::End];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_handles_string_with_single_space() -> TestCaseResult {
    let tokens = lex_expr("\" \"")?;
    let expected = vec![
        Token::Literal(crate::lexer::LiteralToken::Text(Box::from(" "))),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}

#[test]
fn lex_expr_handles_string_with_operator_characters() -> TestCaseResult {
    let tokens = lex_expr("\"+ - * / == != < <= > >=\"")?;
    let expected = vec![
        Token::Literal(crate::lexer::LiteralToken::Text(Box::from(
            "+ - * / == != < <= > >=",
        ))),
        Token::End,
    ];
    prop_assert_eq!(tokens, expected);
    Ok(())
}
