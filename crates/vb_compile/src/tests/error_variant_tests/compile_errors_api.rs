#[test]
fn compile_errors_first_returns_first_error() -> Result<(), Box<dyn std::error::Error>> {
    let source = LAST_STEP_SAVE_SOURCE;
    let result = YamlCompiler::default().parse_ast(source);
    let Err(errors) = result else {
        return Err("expected error".into());
    };
    let first = errors.first();
    check_condition!(first.is_some());
    Ok(())
}

#[test]
fn compile_errors_len_and_is_empty() -> Result<(), Box<dyn std::error::Error>> {
    let source = LAST_STEP_SAVE_SOURCE;
    let result = YamlCompiler::default().parse_ast(source);
    let Err(errors) = result else {
        return Err("expected error".into());
    };
    check_condition!(!errors.is_empty());
    let count = errors.len();
    check_condition!(count >= 1);
    check_assert_eq!(count, errors.as_slice().len());
    Ok(())
}

#[test]
fn compile_errors_iter_works() -> Result<(), Box<dyn std::error::Error>> {
    let source = LAST_STEP_SAVE_SOURCE;
    let result = YamlCompiler::default().parse_ast(source);
    let Err(errors) = result else {
        return Err("expected error".into());
    };
    let count = errors.iter().count();
    check_condition!(count >= 1);
    Ok(())
}

#[test]
fn compile_errors_as_slice_returns_all_errors() -> Result<(), Box<dyn std::error::Error>> {
    let source = LAST_STEP_SAVE_SOURCE;
    let result = YamlCompiler::default().parse_ast(source);
    let Err(errors) = result else {
        return Err("expected error".into());
    };
    let slice = errors.as_slice();
    check_condition!(!slice.is_empty());
    Ok(())
}

#[test]
fn yaml_compiler_default_constructs() {
    let _compiler = YamlCompiler::default();
}

#[test]
fn yaml_compiler_rejects_invalid_source() {
    let source = b"not yaml at all";
    let result = YamlCompiler::default().parse_ast(source);
    assert!(result.is_err());
}

#[test]
fn yaml_compiler_rejects_invalid_source_via_compile() {
    let source = b"not yaml at all";
    let result = YamlCompiler::default().compile(source);
    assert!(result.is_err());
}

#[test]
fn parse_expression_accepts_integer_literals() -> Result<(), Box<dyn std::error::Error>> {
    use crate::expression::{ExpressionLiteral, ParsedExpression, parse_expression};
    let result = parse_expression("42");
    check_condition!(result.is_ok());
    if let Ok(ParsedExpression::Literal(ExpressionLiteral::I64(n))) = result {
        check_assert_eq!(n, 42);
    } else {
        return Err("expected integer literal".into());
    }
    Ok(())
}

#[test]
fn parse_expression_accepts_boolean_literals() -> Result<(), Box<dyn std::error::Error>> {
    use crate::expression::{ExpressionLiteral, ParsedExpression, parse_expression};
    let result = parse_expression("true");
    check_condition!(result.is_ok());
    if let Ok(ParsedExpression::Literal(ExpressionLiteral::Bool(b))) = result {
        check_condition!(b);
    } else {
        return Err("expected boolean literal".into());
    }
    Ok(())
}

#[test]
fn parse_expression_rejects_invalid_syntax() {
    use crate::expression::parse_expression;
    let result = parse_expression("= 1 + 2");
    assert!(result.is_err());
}

#[test]
fn strict_yaml_rejects_alias() {
    use crate::strict_yaml::reject_unsupported_profile_events;
    let result = reject_unsupported_profile_events("&anchor value");
    assert!(result.is_err());
}

#[test]
fn strict_yaml_accepts_single_document() {
    use crate::strict_yaml::reject_unsupported_profile_events;
    let result = reject_unsupported_profile_events("key: value");
    assert!(result.is_ok());
}

#[test]
fn strict_yaml_rejects_multiple_documents() {
    use crate::strict_yaml::reject_unsupported_profile_events;
    let result = reject_unsupported_profile_events("key1: value1\n---\nkey2: value2");
    assert!(result.is_err());
}
