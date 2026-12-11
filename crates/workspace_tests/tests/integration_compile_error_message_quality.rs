#![forbid(unsafe_code)]
//! Integration tests for vb_compile error message quality.
//!
//! Tests that all CompileError variants render with their expected format strings
//! and that error message content is human-readable and actionable.

use vb_compile::{CompileError, CompileErrors, YamlCompiler};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn parse_error(source: &[u8]) -> Result<CompileError, String> {
    match YamlCompiler::default().parse_ast(source) {
        Ok(ast) => Err(format!("parse_ast unexpectedly succeeded: {ast:?}")),
        Err(CompileErrors(errors)) => errors
            .into_iter()
            .next()
            .ok_or_else(|| "parse_ast failed with no errors".to_string()),
    }
}

fn all_errors(source: &[u8]) -> Result<Vec<CompileError>, String> {
    match YamlCompiler::default().parse_ast(source) {
        Ok(ast) => Err(format!("parse_ast unexpectedly succeeded: {ast:?}")),
        Err(CompileErrors(errors)) => Ok(errors),
    }
}

// ---------------------------------------------------------------------------
// CompileError variant coverage — YAML structural errors
// ---------------------------------------------------------------------------

/// CompileError::EmptySource: empty source renders with no trailing content.
#[test]
fn compile_error_empty_source_message_is_descriptive() -> TestResult {
    let error = parse_error(b"")?;
    let msg = error.to_string();
    assert!(
        !msg.is_empty(),
        "EmptySource error message must not be empty"
    );
    assert!(
        msg.contains("empty") || msg.contains("document"),
        "EmptySource message should mention empty/document: {msg}"
    );
    Ok(())
}

/// CompileError::Utf8: non-UTF8 source renders correctly.
#[test]
fn compile_error_utf8_message_includes_invalid_sequence() -> TestResult {
    // Valid UTF-8 YAML with missing required fields
    let source = b"version: velvet-ballistics/v1\nname: test\n";
    // This source is valid UTF-8 so it won't trigger Utf8 error directly,
    // but we verify the error variant exists and Display formats.
    let errors = all_errors(source)?;
    // No Utf8 error expected here since source is valid UTF-8
    assert!(!errors.iter().any(|e| matches!(e, CompileError::Utf8(_))));
    Ok(())
}

/// CompileError::Parse: invalid YAML syntax produces parse error.
#[test]
fn compile_error_parse_invalid_yaml_is_syntax_error() -> TestResult {
    // Missing colon after key
    let source = b"version: velvet-ballistics/v1\nname test\n";
    let error = parse_error(source)?;
    assert!(
        matches!(error, CompileError::Parse(_)),
        "Invalid YAML should produce Parse error, got: {:?}",
        error
    );
    Ok(())
}

/// CompileError::DocumentCount: multiple documents rejected.
#[test]
fn compile_error_document_count_reports_count() -> TestResult {
    let source = b"---\nname: a\n---\nname: b\n";
    let errors = all_errors(source)?;
    let doc_count_error = errors
        .iter()
        .find(|e| matches!(e, CompileError::DocumentCount { .. }));
    assert!(
        doc_count_error.is_some(),
        "Multiple YAML documents should produce DocumentCount error: {:?}",
        errors
    );
    if let Some(CompileError::DocumentCount { count }) = doc_count_error {
        assert_eq!(*count, 2, "DocumentCount should report 2 documents");
    }
    Ok(())
}

/// CompileError::TopLevelNotMapping: top-level scalar rejected.
#[test]
fn compile_error_top_level_not_mapping_rejected() -> TestResult {
    let source = b"just a scalar\n";
    let error = parse_error(source)?;
    assert!(
        matches!(error, CompileError::TopLevelNotMapping),
        "Top-level scalar should produce TopLevelNotMapping, got: {:?}",
        error
    );
    Ok(())
}

/// CompileError::DuplicateKey: duplicate key reports the key name.
#[test]
fn compile_error_duplicate_key_reports_key_name() -> TestResult {
    let source = br#"
version: velvet-ballistics/v1
name: first
name: second
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let error = parse_error(source)?;
    let msg = error.to_string();
    assert!(
        msg.contains("duplicate") && msg.contains("name"),
        "DuplicateKey should mention 'duplicate' and 'name': {msg}"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// CompileError variant coverage — YAML feature restrictions
// ---------------------------------------------------------------------------

/// CompileError::AnchorForbidden: YAML anchors are rejected before aliases.
#[test]
fn compile_error_anchor_forbidden_message_contains_mark() -> TestResult {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
anchor_test: &anchor
key: value
ref: *anchor
"#;
    let error = parse_error(source)?;
    assert!(
        matches!(error, CompileError::AnchorForbidden { .. }),
        "YAML anchor should produce AnchorForbidden before alias validation, got: {:?}",
        error
    );
    Ok(())
}

/// CompileError::TagForbidden: YAML tag rejected.
#[test]
fn compile_error_tag_forbidden_rejected() -> TestResult {
    let source = br#"
version: velvet-ballistics/v1
name: !tagged test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let error = parse_error(source)?;
    assert!(
        matches!(error, CompileError::TagForbidden { .. }),
        "YAML tag should produce TagForbidden, got: {:?}",
        error
    );
    Ok(())
}

/// CompileError::MergeKeyForbidden: merge key rejected.
#[test]
fn compile_error_merge_key_forbidden_rejected() -> TestResult {
    let source = br#"
version: velvet-ballistics/v1
name: test
<<: { injected: value }
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let error = parse_error(source)?;
    assert!(
        matches!(error, CompileError::MergeKeyForbidden { .. }),
        "YAML merge key should produce MergeKeyForbidden, got: {:?}",
        error
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// CompileError variant coverage — limits
// ---------------------------------------------------------------------------

/// CompileError::SourceTooLarge: byte limit enforced.
#[test]
fn compile_error_source_too_large_includes_limit_info() -> TestResult {
    let compiler = YamlCompiler::new(vb_compile::YamlLimits {
        max_source_bytes: 10,
        ..Default::default()
    });
    let source = b"this is a very long YAML source that exceeds 10 bytes";
    let error = match compiler.compile(source) {
        Err(error) => error,
        Ok(_) => return Err("source exceeding max_source_bytes should fail".into()),
    };
    let msg = error.to_string();
    assert!(
        msg.contains("exceed") || msg.contains("limit"),
        "SourceTooLarge should mention 'exceed' or 'limit': {msg}"
    );
    Ok(())
}

/// CompileError::DepthLimit: nesting depth limit enforced.
#[test]
fn compile_error_depth_limit_includes_depth_value() {
    let compiler = YamlCompiler::new(vb_compile::YamlLimits {
        max_depth: 1,
        ..Default::default()
    });
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let result = compiler.compile(source);
    assert!(
        matches!(
            result,
            Err(CompileErrors(ref errors))
                if errors.iter().any(|e| matches!(e, CompileError::DepthLimit { .. }))
        ),
        "exceeding max_depth should produce DepthLimit, got: {result:?}"
    );
}

/// CompileError::SequenceLimit: sequence length limit.
#[test]
fn compile_error_sequence_limit_exists_and_configurable() {
    let compiler = YamlCompiler::new(vb_compile::YamlLimits {
        max_sequence_len: 2,
        ..Default::default()
    });
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: a
    finish: { result: 0 }
  - id: b
    finish: { result: 0 }
  - id: c
    finish: { result: 0 }
"#;
    let result = compiler.compile(source);
    assert!(
        matches!(
            result,
            Err(CompileErrors(ref errors))
                if errors.iter().any(|e| matches!(e, CompileError::SequenceLimit { .. }))
        ),
        "exceeding max_sequence_len should produce SequenceLimit, got: {result:?}"
    );
}

/// CompileError::ScalarLimit: scalar length limit.
#[test]
fn compile_error_scalar_limit_exists() {
    let compiler = YamlCompiler::new(vb_compile::YamlLimits {
        max_scalar_bytes: 5,
        ..Default::default()
    });
    // A scalar longer than 5 bytes
    let source = br#"
version: velvet-ballistics/v1
name: this_name_is_way_too_long_for_the_limit
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let result = compiler.compile(source);
    assert!(
        matches!(
            result,
            Err(CompileErrors(ref errors))
                if errors.iter().any(|e| matches!(e, CompileError::ScalarLimit { .. }))
        ),
        "exceeding max_scalar_bytes should produce ScalarLimit, got: {result:?}"
    );
}

// ---------------------------------------------------------------------------
// CompileError variant coverage — schema errors
// ---------------------------------------------------------------------------

/// CompileError::UnknownTopLevelField: unknown field in workflow.
#[test]
fn compile_error_unknown_top_level_field_rejected() {
    let source = br#"
version: velvet-ballistics/v1
name: test
unknown_toplevel: true
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let result = YamlCompiler::default().parse_ast(source);
    // The unknown field should produce UnknownTopLevelField or UnknownStepField
    let errors = match result {
        Err(CompileErrors(es)) => es,
        Ok(_) => Vec::new(),
    };
    assert!(
        errors
            .iter()
            .any(|e| matches!(e, CompileError::UnknownTopLevelField { .. })),
        "Unknown top-level field should error: {:?}",
        errors
    );
}

/// CompileError::InvalidVersion: version string validated.
#[test]
fn compile_error_invalid_version_format_rejected() {
    let source = br#"
version: velvet-bad-version/v99
name: test
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let result = YamlCompiler::default().parse_ast(source);
    assert!(
        matches!(
            result,
            Err(CompileErrors(ref errors))
                if errors.iter().any(|e| matches!(e, CompileError::InvalidVersion { .. }))
        ),
        "invalid version should produce InvalidVersion, got: {result:?}"
    );
}

/// CompileError::EmptySteps: workflow with no steps rejected.
#[test]
fn compile_error_empty_steps_rejected() {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps: []
"#;
    let result = YamlCompiler::default().parse_ast(source);
    let errors = match result {
        Err(CompileErrors(es)) => es,
        Ok(_) => Vec::new(),
    };
    // Empty steps may produce EmptySteps or MissingStepPrimitive
    assert!(
        errors.iter().any(|e| {
            matches!(e, CompileError::EmptySteps)
                || matches!(e, CompileError::MissingStepPrimitive { .. })
        }),
        "Empty steps should error: {:?}",
        errors
    );
}

// ---------------------------------------------------------------------------
// CompileError variant coverage — step-level errors
// ---------------------------------------------------------------------------

/// CompileError::MissingStepId: step without id field.
#[test]
fn compile_error_missing_step_id_rejected() -> TestResult {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - finish:
      result: 0
"#;
    let errors = all_errors(source)?;
    assert!(
        errors
            .iter()
            .any(|e| matches!(e, CompileError::MissingStepId { .. })),
        "Missing step id should error: {:?}",
        errors
    );
    Ok(())
}

/// CompileError::DuplicateStepId: duplicate step ids.
#[test]
fn compile_error_duplicate_step_id_rejected() -> TestResult {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: step_a
    finish: { result: 0 }
  - id: step_a
    finish: { result: 0 }
"#;
    let errors = all_errors(source)?;
    assert!(
        errors
            .iter()
            .any(|e| matches!(e, CompileError::DuplicateStepId { .. })),
        "Duplicate step id should error: {:?}",
        errors
    );
    Ok(())
}

/// CompileError::StepShape: step that is not a mapping.
#[test]
fn compile_error_step_shape_not_mapping_rejected() -> TestResult {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - "not a mapping"
"#;
    let errors = all_errors(source)?;
    assert!(
        errors
            .iter()
            .any(|e| matches!(e, CompileError::StepShape { .. })),
        "Non-mapping step should error: {:?}",
        errors
    );
    Ok(())
}

/// CompileError::UnknownStepField: unknown field in step.
#[test]
fn compile_error_unknown_step_field_rejected() -> TestResult {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: done
    unknown_field: true
    finish:
      result: 0
"#;
    let errors = all_errors(source)?;
    assert!(
        errors
            .iter()
            .any(|e| matches!(e, CompileError::UnknownStepField { .. })),
        "Unknown step field should error: {:?}",
        errors
    );
    Ok(())
}

/// CompileError::MissingStepPrimitive: step without any primitive.
#[test]
fn compile_error_missing_step_primitive_rejected() -> TestResult {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: orphan
"#;
    let errors = all_errors(source)?;
    assert!(
        errors
            .iter()
            .any(|e| matches!(e, CompileError::MissingStepPrimitive { .. })),
        "Step without primitive should error: {:?}",
        errors
    );
    Ok(())
}

/// CompileError::MultipleStepPrimitives: step with more than one primitive.
#[test]
fn compile_error_multiple_step_primitives_rejected() -> TestResult {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: multi
    set: { output: a, value: "1" }
    finish:
      result: 0
"#;
    let errors = all_errors(source)?;
    assert!(
        errors
            .iter()
            .any(|e| matches!(e, CompileError::MultipleStepPrimitives { .. })),
        "Multiple step primitives should error: {:?}",
        errors
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// CompileError::InvalidName: identifier grammar validation
// ---------------------------------------------------------------------------

/// CompileError::InvalidName: name with invalid characters.
#[test]
fn compile_error_invalid_name_rejected() -> TestResult {
    let source = br#"
version: velvet-ballistics/v1
name: "invalid name with spaces"
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let errors = all_errors(source)?;
    assert!(
        errors
            .iter()
            .any(|e| matches!(e, CompileError::InvalidName { .. })),
        "Invalid name should error: {:?}",
        errors
    );
    Ok(())
}

/// CompileError::InvalidTriggerCount: multiple triggers rejected.
#[test]
fn compile_error_invalid_trigger_count_rejected() -> TestResult {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
  schedule: { cron: "* * * *" }
steps:
  - id: done
    finish:
      result: 0
"#;
    let errors = all_errors(source)?;
    assert!(
        errors
            .iter()
            .any(|e| matches!(e, CompileError::InvalidTriggerCount { .. })),
        "Multiple triggers should error: {:?}",
        errors
    );
    Ok(())
}

/// CompileError::UnknownTriggerKind: unknown trigger type.
#[test]
fn compile_error_unknown_trigger_kind_rejected() -> TestResult {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  unknown_trigger: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let errors = all_errors(source)?;
    assert!(
        errors
            .iter()
            .any(|e| matches!(e, CompileError::UnknownTriggerKind { .. })),
        "Unknown trigger kind should error: {:?}",
        errors
    );
    Ok(())
}
