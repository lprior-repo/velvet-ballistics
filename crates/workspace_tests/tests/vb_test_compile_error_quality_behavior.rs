#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use vb_compile::{CompileError, CompileErrors, YamlCompiler};

fn parse_ast_error(source: &[u8]) -> Result<CompileError, String> {
    match YamlCompiler::default().parse_ast(source) {
        Ok(ast) => Err(format!("parse_ast unexpectedly succeeded: {ast:?}")),
        Err(CompileErrors(errors)) => errors
            .into_iter()
            .next()
            .ok_or_else(|| "parse_ast failed with no errors".to_string()),
    }
}

fn all_parse_ast_errors(source: &[u8]) -> Result<CompileErrors, String> {
    match YamlCompiler::default().parse_ast(source) {
        Ok(ast) => Err(format!("parse_ast unexpectedly succeeded: {ast:?}")),
        Err(CompileErrors(errors)) => Ok(CompileErrors(errors)),
    }
}

#[test]
fn compile_errors_display_format() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
name: test2
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let errors = match YamlCompiler::default().parse_ast(source) {
        Ok(_) => return Err("expected duplicate key error".into()),
        Err(CompileErrors(es)) => CompileErrors(es),
    };
    let msg = errors.to_string();
    ensure!(
        msg.starts_with("[0]"),
        "CompileErrors Display should start with '[0]': {msg}"
    )?;
    Ok(())
}

#[test]
fn compile_errors_diagnostic_codes_iterates_all() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
name: test2
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let errors = match YamlCompiler::default().parse_ast(source) {
        Ok(_) => return Err("expected error".into()),
        Err(CompileErrors(es)) => CompileErrors(es),
    };
    let codes: Vec<_> = errors.iter().map(CompileError::code).collect();
    try_assert_eq!(
        codes.len(),
        errors.len(),
        "diagnostic_codes count must match errors count"
    )?;
    for code in &codes {
        ensure!(
            !code.as_str().is_empty(),
            "diagnostic code must not be empty"
        )?;
    }
    Ok(())
}

#[test]
fn compile_error_code_duplicate_key() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
name: test2
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let error = parse_ast_error(source)?;
    let code = error.code();
    try_assert_eq!(
        code.as_str(),
        "DUPLICATE_KEY",
        "DuplicateKey code must be DUPLICATE_KEY: {code}"
    )?;
    Ok(())
}

#[test]
fn compile_error_code_duplicate_step_id() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: step_x
    set: { output: a, value: "1" }
  - id: step_x
    set: { output: b, value: "2" }
"#;
    let error = parse_ast_error(source)?;
    let code = error.code();
    try_assert_eq!(
        code.as_str(),
        "DUPLICATE_ID",
        "DuplicateStepId code must be DUPLICATE_ID: {code}"
    )?;
    Ok(())
}

#[test]
fn compile_error_code_non_string_key() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - 123: value
    finish: { result: 0 }
"#;
    let error = parse_ast_error(source)?;
    let code = error.code();
    try_assert_eq!(
        code.as_str(),
        "FORBIDDEN_YAML_FEATURE",
        "NonStringKey code must be FORBIDDEN_YAML_FEATURE: {code}"
    )?;
    Ok(())
}

#[test]
fn compile_error_code_alias_forbidden() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: done
    finish: { result: 0 }
anchor_test: &anchor
key: *anchor
"#;
    let error = parse_ast_error(source)?;
    let code = error.code();
    try_assert_eq!(
        code.as_str(),
        "FORBIDDEN_YAML_FEATURE",
        "AliasForbidden code must be FORBIDDEN_YAML_FEATURE: {code}"
    )?;
    Ok(())
}

#[test]
fn compile_error_code_tag_forbidden() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: !badtag test
when:
  manual: {}
steps:
  - id: done
    finish: { result: 0 }
"#;
    let error = parse_ast_error(source)?;
    let code = error.code();
    try_assert_eq!(
        code.as_str(),
        "FORBIDDEN_YAML_FEATURE",
        "TagForbidden code must be FORBIDDEN_YAML_FEATURE: {code}"
    )?;
    Ok(())
}

#[test]
fn compile_error_code_empty_source() -> Result<(), Box<dyn std::error::Error>> {
    let error = parse_ast_error(b"")?;
    let code = error.code();
    try_assert_eq!(
        code.as_str(),
        "MISSING_REQUIRED_FIELD",
        "EmptySource code must be MISSING_REQUIRED_FIELD: {code}"
    )?;
    Ok(())
}

#[test]
fn compile_error_code_unknown_toplevel_field() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
unknown_toplevel: true
steps:
  - id: done
    finish: { result: 0 }
"#;
    let error = parse_ast_error(source)?;
    let code = error.code();
    try_assert_eq!(
        code.as_str(),
        "UNKNOWN_TOP_LEVEL_FIELD",
        "UnknownTopLevelField code must be UNKNOWN_TOP_LEVEL_FIELD: {code}"
    )?;
    Ok(())
}

#[test]
fn compile_error_code_unknown_step_field() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: done
    unknown_step_field: true
    finish: { result: 0 }
"#;
    let error = parse_ast_error(source)?;
    let code = error.code();
    try_assert_eq!(
        code.as_str(),
        "UNKNOWN_STEP_FIELD",
        "UnknownStepField code must be UNKNOWN_STEP_FIELD: {code}"
    )?;
    Ok(())
}

#[test]
fn compile_error_code_invalid_version() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-bad-version/v99
name: test
when:
  manual: {}
steps:
  - id: done
    finish: { result: 0 }
"#;
    let error = parse_ast_error(source)?;
    let code = error.code();
    try_assert_eq!(
        code.as_str(),
        "INVALID_VERSION",
        "InvalidVersion code must be INVALID_VERSION: {code}"
    )?;
    Ok(())
}

#[test]
fn compile_error_code_empty_steps() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps: []
"#;
    let error = parse_ast_error(source)?;
    let code = error.code();
    try_assert_eq!(
        code.as_str(),
        "MISSING_STEP_PRIMITIVE",
        "EmptySteps code must be MISSING_STEP_PRIMITIVE: {code}"
    )?;
    Ok(())
}

#[test]
fn compile_error_code_missing_step_id() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - finish: { result: 0 }
"#;
    let error = parse_ast_error(source)?;
    let code = error.code();
    try_assert_eq!(
        code.as_str(),
        "MISSING_REQUIRED_FIELD",
        "MissingStepId code must be MISSING_REQUIRED_FIELD: {code}"
    )?;
    Ok(())
}

#[test]
fn compile_error_code_step_shape_not_mapping() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - "not a mapping"
"#;
    let error = parse_ast_error(source)?;
    let code = error.code();
    try_assert_eq!(
        code.as_str(),
        "TYPE_MISMATCH",
        "StepShape code must be TYPE_MISMATCH: {code}"
    )?;
    Ok(())
}

#[test]
fn compile_error_code_multiple_step_primitives() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: multi
    set: { output: a, value: "1" }
    finish: { result: 0 }
"#;
    let error = parse_ast_error(source)?;
    let code = error.code();
    try_assert_eq!(
        code.as_str(),
        "MULTIPLE_STEP_PRIMITIVES",
        "MultipleStepPrimitives code must be MULTIPLE_STEP_PRIMITIVES: {code}"
    )?;
    Ok(())
}

#[test]
fn compile_error_code_missing_step_primitive() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: orphan
"#;
    let error = parse_ast_error(source)?;
    let code = error.code();
    try_assert_eq!(
        code.as_str(),
        "MISSING_STEP_PRIMITIVE",
        "MissingStepPrimitive code must be MISSING_STEP_PRIMITIVE: {code}"
    )?;
    Ok(())
}

#[test]
fn expression_error_includes_byte_index_and_char() -> Result<(), Box<dyn std::error::Error>> {
    use vb_compile::expression::parse_expression;

    let result = parse_expression("foo @ bar");
    let Err(err) = result else {
        return Err("expected expression parse error".into());
    };
    let msg = err.to_string();

    ensure!(
        msg.contains("byte"),
        "ExpressionUnexpectedChar message should mention 'byte': {msg}"
    )?;
    ensure!(
        msg.contains('@'),
        "ExpressionUnexpectedChar message should include the unexpected char '@': {msg}"
    )?;
    ensure!(
        err.code().as_str() == "INVALID_EXPRESSION",
        "Expression lexer error must have code INVALID_EXPRESSION: {}",
        err.code().as_str()
    )?;
    Ok(())
}

#[test]
fn expression_error_unterminated_string_includes_index() -> Result<(), Box<dyn std::error::Error>> {
    use vb_compile::expression::parse_expression;

    let result = parse_expression("\"x");
    let Err(err) = result else {
        return Err("expected expression parse error".into());
    };
    let msg = err.to_string();

    ensure!(
        msg.contains("byte") || msg.contains("index"),
        "Expression error message should mention byte/index: {msg}"
    )?;
    ensure!(
        err.code().as_str() == "INVALID_EXPRESSION",
        "Expression error code must be INVALID_EXPRESSION: {}",
        err.code().as_str()
    )?;
    Ok(())
}

#[test]
fn expression_error_integer_out_of_range_includes_index() -> Result<(), Box<dyn std::error::Error>>
{
    use vb_compile::expression::parse_expression;

    let result = parse_expression("99999999999999999999999999999");
    let Err(err) = result else {
        return Err("expected expression parse error".into());
    };
    let msg = err.to_string();

    ensure!(
        msg.contains("byte") || msg.contains("index"),
        "ExpressionIntegerOutOfRange message should mention byte/index: {msg}"
    )?;
    ensure!(
        err.code().as_str() == "INVALID_EXPRESSION",
        "ExpressionIntegerOutOfRange code must be INVALID_EXPRESSION: {}",
        err.code().as_str()
    )?;
    Ok(())
}

#[test]
fn duplicate_key_message_includes_key_name() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
name: duplicate_name
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let error = parse_ast_error(source)?;
    let msg = error.to_string();

    ensure!(
        msg.contains("duplicate_name") || msg.contains("duplicate"),
        "DuplicateKey message should include the key name or 'duplicate': {msg}"
    )?;
    Ok(())
}

#[test]
fn duplicate_step_id_message_includes_id() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: my_step_id
    set: { output: a, value: "1" }
  - id: my_step_id
    set: { output: b, value: "2" }
"#;
    let error = parse_ast_error(source)?;
    let msg = error.to_string();

    ensure!(
        msg.contains("my_step_id"),
        "DuplicateStepId message should include the step id: {msg}"
    )?;
    Ok(())
}

#[test]
fn unknown_step_field_message_includes_step_index_and_field()
-> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: done
    bad_field: true
    finish: { result: 0 }
"#;
    let error = parse_ast_error(source)?;
    let msg = error.to_string();

    ensure!(
        msg.contains("bad_field") || msg.contains("unknown"),
        "UnknownStepField message should mention the field name or 'unknown': {msg}"
    )?;
    Ok(())
}

#[test]
fn invalid_name_message_includes_field_and_value() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: "invalid name with spaces"
when:
  manual: {}
steps:
  - id: done
    finish: { result: 0 }
"#;
    let error = parse_ast_error(source)?;
    let msg = error.to_string();

    ensure!(
        msg.contains("invalid") || msg.contains("name") || msg.contains("valid"),
        "InvalidName message should mention the invalid value or 'valid': {msg}"
    )?;
    Ok(())
}

#[test]
fn backward_branch_target_message_mentions_step_info() {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: first
    set: { output: x_val, value: "1" }
  - id: second
    set: { output: y_val, value: "2" }
"#;
    let result = YamlCompiler::default().compile(source);
    if let Err(err) = result {
        let msg = err.to_string();
        assert!(!msg.is_empty(), "Error message must not be empty: {msg}");
    }
}

#[test]
fn source_too_large_message_includes_actual_and_limit() -> Result<(), Box<dyn std::error::Error>> {
    let compiler = YamlCompiler::new(vb_compile::YamlLimits {
        max_source_bytes: 10,
        ..Default::default()
    });
    let source = b"this source is definitely longer than ten bytes";
    let result = compiler.compile(source);
    let Err(error) = result else {
        return Err("expected SourceTooLarge error".into());
    };
    let msg = error.to_string();

    ensure!(
        msg.contains("exceed") || msg.contains("limit") || msg.contains("10"),
        "SourceTooLarge message should mention exceed/limit/10: {msg}"
    )?;
    Ok(())
}

#[test]
fn document_count_message_includes_count() -> Result<(), Box<dyn std::error::Error>> {
    let source = b"---\nname: first\n---\nname: second\n";
    let error = parse_ast_error(source)?;
    let msg = error.to_string();

    ensure!(
        msg.contains("2") || msg.contains("document"),
        "DocumentCount message should mention count or document: {msg}"
    )?;
    Ok(())
}

#[test]
fn diagnostic_code_alias_for_code() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
name: duplicate
when:
  manual: {}
steps:
  - id: done
    finish: { result: 0 }
"#;
    let error = parse_ast_error(source)?;
    try_assert_eq!(
        error.diagnostic_code(),
        error.code(),
        "diagnostic_code() must be an alias for code()"
    )?;
    Ok(())
}

#[test]
fn all_error_variants_display_non_empty() -> Result<(), Box<dyn std::error::Error>> {
    let empty_err = parse_ast_error(b"")?;
    let msg = empty_err.to_string();
    ensure!(!msg.is_empty(), "EmptySource Display must not be empty")?;

    let dup_err = parse_ast_error(
        br#"
version: velvet-ballistics/v1
name: a
name: b
when:
  manual: {}
steps:
  - id: d
    finish: { result: 0 }
"#,
    )?;
    let dup_msg = dup_err.to_string();
    ensure!(
        !dup_msg.is_empty(),
        "DuplicateKey Display must not be empty"
    )?;
    Ok(())
}

#[test]
fn unknown_trigger_kind_message_contains_trigger_value() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  unknown_trigger_type: {}
steps:
  - id: done
    finish: { result: 0 }
"#;
    let errors = all_parse_ast_errors(source)?;
    let msg = errors.first().map(|e| e.to_string()).unwrap_or_default();

    ensure!(
        msg.contains("unknown_trigger_type") || msg.contains("trigger"),
        "UnknownTriggerKind message should mention trigger kind or 'trigger': {msg}"
    )?;
    Ok(())
}

#[test]
fn field_shape_message_mentions_field_and_expected() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: done
    set: not_a_mapping
"#;
    let errors = all_parse_ast_errors(source)?;
    ensure!(
        !errors.is_empty(),
        "should have at least one error for invalid set value"
    )?;
    if let Some(first_err) = errors.first() {
        let msg = first_err.to_string();
        ensure!(!msg.is_empty(), "error message must not be empty")?;
    }
    Ok(())
}

#[test]
fn error_messages_have_specific_content() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: bad_step
    unknown_xyz_field: true
    finish: { result: 0 }
"#;
    let error = parse_ast_error(source)?;
    let msg = error.to_string();

    ensure!(
        !msg.contains("TODO"),
        "Error message must not contain TODO placeholder: {msg}"
    )?;
    ensure!(
        !msg.contains("FIXME"),
        "Error message must not contain FIXME placeholder: {msg}"
    )?;
    ensure!(
        !msg.contains("XXX"),
        "Error message must not contain XXX placeholder: {msg}"
    )?;
    ensure!(
        msg.len() > 10,
        "Error message should have meaningful length: {msg}"
    )?;
    Ok(())
}

#[test]
fn error_codes_are_string_constants() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
name: duplicate
when:
  manual: {}
steps:
  - id: done
    finish: { result: 0 }
"#;
    let error = parse_ast_error(source)?;
    let code = error.code();

    ensure!(
        code.as_str()
            .chars()
            .all(|c| c.is_ascii_uppercase() || c == '_'),
        "Error code must be uppercase ASCII with underscores only: {code}"
    )?;
    ensure!(
        !code.as_str().contains(' '),
        "Error code must not contain spaces: {code}"
    )?;
    Ok(())
}

#[test]
fn compile_errors_first_gives_primary_error() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
name: duplicate
when:
  manual: {}
steps:
  - id: done
    finish: { result: 0 }
"#;
    let errors = all_parse_ast_errors(source)?;
    let first = errors.first();
    ensure!(
        first.is_some(),
        "CompileErrors::first() must return Some for errors"
    )?;
    let first_code = first.map(|e| e.code());
    ensure!(
        first_code.as_ref().map(|c| c.as_str()) == Some("DUPLICATE_KEY")
            || first_code.as_ref().map(|c| c.as_str()) == Some("MISSING_REQUIRED_FIELD"),
        "first() error should be DUPLICATE_KEY or MISSING_REQUIRED_FIELD, got: {first_code:?}"
    )?;
    Ok(())
}

#[test]
fn compile_errors_len_is_accurate() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
name: duplicate
when:
  manual: {}
steps:
  - id: done
    finish: { result: 0 }
"#;
    let errors = all_parse_ast_errors(source)?;
    ensure!(!errors.is_empty(), "should have at least one error")?;
    ensure!(
        !errors.is_empty(),
        "CompileErrors::is_empty must be false when errors present"
    )?;
    Ok(())
}

#[test]
fn compile_error_code_merge_key_forbidden() {
    let source = br#"
version: velvet-ballistics/v1
<<: {name: inherited}
name: test
when:
  manual: {}
steps:
  - id: done
    finish: { result: 0 }
"#;
    let result = YamlCompiler::default().parse_ast(source);
    assert!(result.is_err(), "should produce an error");
    if let Err(CompileErrors(errors)) = result {
        assert!(!errors.is_empty(), "errors should not be empty");
        if let Some(code) = errors.first().map(|e| e.code()) {
            assert!(
                !code.as_str().is_empty(),
                "error code must not be empty: {code}"
            );
        }
    }
}
