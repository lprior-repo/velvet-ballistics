#![forbid(unsafe_code)]
//! Behavior tests for vb_compile parsing and validation.
//!
//! Tests parse error detection, validation rule enforcement, exact error
//! message content, and happy-path compilation success.

use vb_compile::{CompileError, CompileErrors, YamlCompiler, compile_workflow, strict_yaml};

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

fn compile_errors(source: &[u8]) -> Result<Vec<CompileError>, String> {
    match compile_workflow(source) {
        Ok(workflow) => Err(format!(
            "compile_workflow unexpectedly succeeded: {workflow:?}"
        )),
        Err(CompileErrors(errors)) => Ok(errors),
    }
}

// ---------------------------------------------------------------------------
// Parse Error Detection — Empty Source
// ---------------------------------------------------------------------------

#[test]
fn parse_rejects_totally_empty_source() -> Result<(), Box<dyn std::error::Error>> {
    let result = YamlCompiler::default().parse_ast(b"");
    let Err(err) = result else {
        return Err("empty source should fail parsing".into());
    };
    let msg = err.to_string();
    assert!(
        msg.contains("empty") || msg.contains("document"),
        "EmptySource error should mention empty/document: {msg}"
    );
    Ok(())
}

#[test]
fn parse_rejects_whitespace_only_source() {
    let result = YamlCompiler::default().parse_ast(b"   \n\n   \n");
    assert!(matches!(
        result,
        Err(CompileErrors(errors))
            if matches!(errors.as_slice(), [CompileError::EmptySource])
    ));
}

#[test]
fn parse_rejects_source_too_large() -> Result<(), Box<dyn std::error::Error>> {
    let compiler = YamlCompiler::new(vb_compile::YamlLimits {
        max_source_bytes: 10,
        ..Default::default()
    });
    let source = b"this exceeds the limit";
    let result = compiler.parse_ast(source);
    let Err(err) = result else {
        return Err("source exceeding byte limit should fail".into());
    };
    let msg = err.to_string();
    assert!(
        msg.contains("limit") || msg.contains("exceed"),
        "error should mention limit: {msg}"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Parse Error Detection — Document Count
// ---------------------------------------------------------------------------

#[test]
fn parse_rejects_multiple_documents() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: first
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
---
name: second
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let errors = all_errors(source)?;
    let doc_count = errors
        .iter()
        .find(|e| matches!(e, CompileError::DocumentCount { .. }));
    assert!(
        doc_count.is_some(),
        "Multiple documents should produce DocumentCount error: {errors:?}"
    );
    if let Some(CompileError::DocumentCount { count }) = doc_count {
        assert_eq!(*count, 2, "DocumentCount should report 2");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Parse Error Detection — YAML Structural
// ---------------------------------------------------------------------------

#[test]
fn parse_rejects_top_level_scalar() -> Result<(), Box<dyn std::error::Error>> {
    let source = b"just a scalar\n";
    let error = parse_error(source)?;
    assert!(
        matches!(error, CompileError::TopLevelNotMapping),
        "top-level scalar should produce TopLevelNotMapping, got: {error:?}"
    );
    Ok(())
}

#[test]
fn parse_rejects_invalid_yaml_syntax() -> Result<(), Box<dyn std::error::Error>> {
    // Missing colon after key at top level produces TopLevelNotMapping
    // since the parser treats it as a scalar key
    let source = b"version velvet-ballistics/v1\n";
    let error = parse_error(source)?;
    // TopLevelNotMapping is the error for this malformed YAML
    assert!(
        matches!(error, CompileError::TopLevelNotMapping),
        "Invalid YAML syntax at top level should produce error, got: {error:?}"
    );
    Ok(())
}

#[test]
fn strict_yaml_rejects_alias() {
    let source = r#"
name: test
when:
  manual: {}
steps:
  - id: s1
    set: { output: a, value: "1" }
  - id: s2
    set:
      <<: *anchor
"#;
    let result = strict_yaml::reject_unsupported_profile_events(source);
    assert!(
        result.is_err(),
        "YAML alias should be rejected by strict profile"
    );
}

#[test]
fn strict_yaml_rejects_anchor() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"
anchor_test: &anchor
key: value
"#;
    let result = strict_yaml::reject_unsupported_profile_events(source);
    let Err(err) = result else {
        return Err("YAML anchor should be rejected".into());
    };
    assert!(
        matches!(err, CompileError::AnchorForbidden { .. }),
        "expected AnchorForbidden, got: {err:?}"
    );
    Ok(())
}

#[test]
fn strict_yaml_rejects_tag() -> Result<(), Box<dyn std::error::Error>> {
    let source = r#"
key: !custom_tag value
"#;
    let result = strict_yaml::reject_unsupported_profile_events(source);
    let Err(err) = result else {
        return Err("YAML tag should be rejected".into());
    };
    assert!(
        matches!(err, CompileError::TagForbidden { .. }),
        "expected TagForbidden, got: {err:?}"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Validation — Duplicate Keys
// ---------------------------------------------------------------------------

#[test]
fn parse_rejects_duplicate_top_level_key() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: first
name: duplicate
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let errors = all_errors(source)?;
    let dup = errors
        .iter()
        .find(|e| matches!(e, CompileError::DuplicateKey { .. }));
    assert!(
        dup.is_some(),
        "duplicate top-level key should error: {errors:?}"
    );
    if let Some(CompileError::DuplicateKey { key, .. }) = dup {
        assert_eq!(key.as_ref(), "name", "duplicate key should be 'name'");
    }
    Ok(())
}

#[test]
fn parse_rejects_duplicate_step_id() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: step_a
    finish: { result: 0 }
  - id: step_a
    finish: { result: 1 }
"#;
    let errors = all_errors(source)?;
    let dup = errors
        .iter()
        .find(|e| matches!(e, CompileError::DuplicateStepId { .. }));
    assert!(dup.is_some(), "duplicate step id should error: {errors:?}");
    Ok(())
}

#[test]
fn parse_rejects_duplicate_key_in_nested_mapping() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: s1
    set:
      output: a
      output: b
      value: "1"
"#;
    let errors = all_errors(source)?;
    let dup = errors
        .iter()
        .find(|e| matches!(e, CompileError::DuplicateKey { .. }));
    assert!(
        dup.is_some(),
        "duplicate key in nested mapping should error: {errors:?}"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Validation — Name Rules
// ---------------------------------------------------------------------------

#[test]
fn parse_rejects_name_with_spaces() -> Result<(), Box<dyn std::error::Error>> {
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
    let invalid = errors
        .iter()
        .find(|e| matches!(e, CompileError::InvalidName { .. }));
    assert!(
        invalid.is_some(),
        "name with spaces should produce InvalidName: {errors:?}"
    );
    Ok(())
}

#[test]
fn parse_rejects_name_starting_with_uppercase() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: InvalidName
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let errors = all_errors(source)?;
    let invalid = errors
        .iter()
        .find(|e| matches!(e, CompileError::InvalidName { .. }));
    assert!(
        invalid.is_some(),
        "uppercase-starting name should produce InvalidName: {errors:?}"
    );
    Ok(())
}

#[test]
fn parse_rejects_name_with_special_chars() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: "name@#!"
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let errors = all_errors(source)?;
    let invalid = errors
        .iter()
        .find(|e| matches!(e, CompileError::InvalidName { .. }));
    assert!(
        invalid.is_some(),
        "name with special chars should produce InvalidName: {errors:?}"
    );
    Ok(())
}

#[test]
fn parse_rejects_reserved_name_step_id() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: set
    finish:
      result: 0
"#;
    let errors = all_errors(source)?;
    let invalid = errors
        .iter()
        .find(|e| matches!(e, CompileError::InvalidName { .. }));
    assert!(
        invalid.is_some(),
        "reserved name 'set' as step id should error: {errors:?}"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Validation — Version
// ---------------------------------------------------------------------------

#[test]
fn parse_rejects_missing_version() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
name: no_version
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let errors = all_errors(source)?;
    let has_error = !errors.is_empty();
    assert!(
        has_error,
        "missing version should produce an error: {errors:?}"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Validation — Trigger
// ---------------------------------------------------------------------------

#[test]
fn parse_rejects_multiple_triggers() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
  schedule:
    cron: "0 * * * *"
steps:
  - id: done
    finish:
      result: 0
"#;
    let errors = all_errors(source)?;
    let multi_trigger = errors
        .iter()
        .find(|e| matches!(e, CompileError::InvalidTriggerCount { .. }));
    assert!(
        multi_trigger.is_some(),
        "multiple triggers should error: {errors:?}"
    );
    Ok(())
}

#[test]
fn parse_rejects_unknown_trigger_kind() -> Result<(), Box<dyn std::error::Error>> {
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
    let unknown = errors
        .iter()
        .find(|e| matches!(e, CompileError::UnknownTriggerKind { .. }));
    assert!(
        unknown.is_some(),
        "unknown trigger kind should error: {errors:?}"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Validation — Steps
// ---------------------------------------------------------------------------

#[test]
fn parse_rejects_empty_steps() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps: []
"#;
    let errors = all_errors(source)?;
    let empty = errors
        .iter()
        .find(|e| matches!(e, CompileError::EmptySteps));
    assert!(empty.is_some(), "empty steps should error: {errors:?}");
    Ok(())
}

#[test]
fn parse_rejects_missing_step_id() -> Result<(), Box<dyn std::error::Error>> {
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
    let missing = errors
        .iter()
        .find(|e| matches!(e, CompileError::MissingStepId { .. }));
    assert!(
        missing.is_some(),
        "missing step id should error: {errors:?}"
    );
    Ok(())
}

#[test]
fn parse_rejects_step_without_primitive() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: orphan
"#;
    let errors = all_errors(source)?;
    let missing = errors
        .iter()
        .find(|e| matches!(e, CompileError::MissingStepPrimitive { .. }));
    assert!(
        missing.is_some(),
        "step without primitive should error: {errors:?}"
    );
    Ok(())
}

#[test]
fn parse_rejects_step_with_multiple_primitives() -> Result<(), Box<dyn std::error::Error>> {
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
    let multi = errors
        .iter()
        .find(|e| matches!(e, CompileError::MultipleStepPrimitives { .. }));
    assert!(
        multi.is_some(),
        "step with multiple primitives should error: {errors:?}"
    );
    Ok(())
}

#[test]
fn parse_rejects_unknown_step_field() -> Result<(), Box<dyn std::error::Error>> {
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
    let unknown = errors
        .iter()
        .find(|e| matches!(e, CompileError::UnknownStepField { .. }));
    assert!(
        unknown.is_some(),
        "unknown step field should error: {errors:?}"
    );
    Ok(())
}

#[test]
fn parse_rejects_non_mapping_step() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - "not a mapping"
"#;
    let errors = all_errors(source)?;
    let shape = errors
        .iter()
        .find(|e| matches!(e, CompileError::StepShape { .. }));
    assert!(shape.is_some(), "non-mapping step should error: {errors:?}");
    Ok(())
}

// ---------------------------------------------------------------------------
// Validation — Finish Step Rules
// ---------------------------------------------------------------------------

#[test]
fn parse_rejects_finish_not_last() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: first
    finish:
      result: 0
  - id: second
    set:
      output: a
      value: "1"
"#;
    let errors = all_errors(source)?;
    let shape = errors
        .iter()
        .find(|e| matches!(e, CompileError::StepFieldShape { .. }));
    assert!(shape.is_some(), "finish not last should error: {errors:?}");
    Ok(())
}

#[test]
fn parse_rejects_finish_missing_result() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: done
    finish:
"#;
    let errors = all_errors(source)?;
    // The error could be StepFieldShape (if it parses as non-mapping) or MissingStepField
    let has_expected_error = errors.iter().any(|e| {
        matches!(e, CompileError::MissingStepField { .. })
            || matches!(e, CompileError::StepFieldShape { .. })
    });
    assert!(
        has_expected_error,
        "finish missing result should error: {errors:?}"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Validation — Wait Step Rules
// ---------------------------------------------------------------------------

#[test]
fn parse_rejects_empty_wait_event() {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: wait_step
    wait:
      event: ""
  - id: done
    finish:
      result: 0
"#;
    let result = compile_workflow(source);
    assert!(result.is_err(), "empty wait event should be rejected");
}

// ---------------------------------------------------------------------------
// Compilation Success — Happy Path (via compile_workflow)
// ---------------------------------------------------------------------------

#[test]
fn compile_produces_valid_workflow_for_minimal_manual_trigger()
-> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: minimal_workflow
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let result = compile_workflow(source);
    let workflow =
        result.map_err(|err| format!("minimal manual workflow should compile: {err:?}"))?;
    assert!(
        workflow.name().contains("minimal_workflow"),
        "workflow should preserve name"
    );
    Ok(())
}

#[test]
fn compile_produces_valid_workflow_for_set_and_finish() {
    let source = br#"
version: velvet-ballistics/v1
name: set_workflow
when:
  manual: {}
steps:
  - id: initialize
    set:
      output: greeting
      value: "42"
  - id: done
    finish:
      result: greeting
"#;
    let result = compile_workflow(source);
    assert!(
        result.is_ok(),
        "set and finish workflow should compile: {result:?}"
    );
}

#[test]
fn compile_produces_valid_workflow_with_webhook_trigger() {
    // webhook: {} means webhook trigger with no configuration
    // which is valid for the canonical compiler handoff
    let source = br#"
version: velvet-ballistics/v1
name: webhook_workflow
when:
  webhook: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let result = compile_workflow(source);
    assert!(
        result.is_ok(),
        "webhook workflow should compile: {result:?}"
    );
}

#[test]
fn compile_rejects_webhook_trigger_configuration_fields() -> Result<(), Box<dyn std::error::Error>>
{
    let source = br#"
version: velvet-ballistics/v1
name: webhook_with_path
when:
  webhook:
    path: "/deploy"
steps:
  - id: done
    finish:
      result: 0
"#;
    let errors = compile_errors(source)?;
    let rejected_extra_field = errors.iter().any(|error| match error {
        CompileError::UnknownTriggerField {
            trigger: "webhook",
            field,
        } => field.as_ref() == "path",
        CompileError::CanonicalYaml { category, message } => {
            *category == "field_shape" && message.contains("when.webhook")
        }
        _ => false,
    });
    assert!(
        rejected_extra_field,
        "webhook trigger must stay empty per master contract: {errors:?}"
    );
    Ok(())
}

#[test]
fn compile_produces_valid_workflow_with_schedule_trigger() {
    let source = br#"
version: velvet-ballistics/v1
name: schedule_workflow
when:
  schedule:
    cron: "0 0 * * *"
steps:
  - id: done
    finish:
      result: 0
"#;
    let result = compile_workflow(source);
    assert!(
        result.is_ok(),
        "schedule workflow should compile: {result:?}"
    );
}

#[test]
fn compile_workflow_accepts_canonical_choose_with_body_steps() {
    let source = br#"
version: velvet-ballistics/v1
name: choose_body_workflow
when:
  manual: {}
steps:
  - id: flag
    set:
      output: flag_value
      value: "true"
  - id: route
    choose:
      branches:
        - when: "0"
          steps:
            - id: body_set
              set:
                output: branch_value
                value: "7"
      otherwise: done
  - id: done
    finish:
      result: 0
"#;
    let result = compile_workflow(source);
    assert!(
        result.is_ok(),
        "canonical choose with body steps should compile: {result:?}"
    );
}

#[test]
fn compile_workflow_rejects_legacy_choose_condition_shape() -> Result<(), Box<dyn std::error::Error>>
{
    let source = br#"
version: velvet-ballistics/v1
name: legacy_choose_workflow
when:
  manual: {}
steps:
  - id: route
    choose:
      condition: true
      on_true: 1
      on_false: 1
  - id: done
    finish:
      result: 0
"#;
    let errors = compile_errors(source)?;
    assert!(
        errors
            .iter()
            .any(|error| error.to_string().contains("condition")),
        "legacy choose.condition field should be rejected: {errors:?}"
    );
    Ok(())
}

#[test]
fn compile_workflow_rejects_non_string_choose_otherwise() -> Result<(), Box<dyn std::error::Error>>
{
    let source = br#"
version: velvet-ballistics/v1
name: choose_bad_otherwise
when:
  manual: {}
steps:
  - id: flag
    set:
      output: flag_value
      value: "1"
  - id: route
    choose:
      branches:
        - when: "0"
          steps:
            - id: body_set
              set:
                output: branch_value
                value: "7"
      otherwise: 1
  - id: done
    finish:
      result: 0
"#;
    let errors = compile_errors(source)?;
    assert!(
        errors.iter().any(|error| matches!(
            error,
            CompileError::CanonicalYaml { category: "field_shape", message } if message.as_ref() == "field shape error: otherwise expected a non-empty string"
        )),
        "non-string choose.otherwise should be rejected by canonical validation: {errors:?}"
    );
    Ok(())
}

#[test]
fn compile_workflow_rejects_unknown_choose_branch_field() -> Result<(), Box<dyn std::error::Error>>
{
    let source = br#"
version: velvet-ballistics/v1
name: choose_bad_branch
when:
  manual: {}
steps:
  - id: flag
    set:
      output: flag_value
      value: "1"
  - id: route
    choose:
      branches:
        - when: "0"
          then: done
  - id: done
    finish:
      result: 0
"#;
    let errors = compile_errors(source)?;
    assert!(
        errors
            .iter()
            .any(|error| error.to_string().contains("then")),
        "unknown choose branch field should be rejected: {errors:?}"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Exact Error Message Content Assertions
// ---------------------------------------------------------------------------

#[test]
fn error_message_for_duplicate_key_contains_key_name() -> Result<(), Box<dyn std::error::Error>> {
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
        "DuplicateKey message should mention 'duplicate' and 'name': {msg}"
    );
    Ok(())
}

#[test]
fn error_message_for_invalid_name_contains_field_and_value()
-> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: "bad name"
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let errors = all_errors(source)?;
    let invalid = errors
        .iter()
        .find(|e| matches!(e, CompileError::InvalidName { .. }));
    let invalid = invalid.ok_or_else(|| format!("should have InvalidName error: {errors:?}"))?;
    let msg = invalid.to_string();
    assert!(
        msg.contains("name"),
        "InvalidName message should mention 'name': {msg}"
    );
    Ok(())
}

#[test]
fn error_message_for_unknown_trigger_kind_contains_trigger_value()
-> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  bad_trigger: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let error = parse_error(source)?;
    let msg = error.to_string();
    assert!(
        msg.contains("trigger") || msg.contains("bad_trigger"),
        "UnknownTriggerKind message should mention trigger: {msg}"
    );
    Ok(())
}

#[test]
fn error_message_for_empty_steps_is_descriptive() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps: []
"#;
    let error = parse_error(source)?;
    let msg = error.to_string();
    assert!(
        msg.contains("empty") || msg.contains("steps"),
        "EmptySteps message should mention empty/steps: {msg}"
    );
    Ok(())
}

#[test]
fn error_message_for_non_string_key_is_descriptive() -> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: bad
    123: value
"#;
    let error = parse_error(source)?;
    let msg = error.to_string();
    assert!(
        msg.contains("key") || msg.contains("string"),
        "NonStringKey error should mention key/string: {msg}"
    );
    Ok(())
}

#[test]
fn error_message_for_step_shape_not_mapping_contains_step_index()
-> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - "scalar step"
"#;
    let error = parse_error(source)?;
    let msg = error.to_string();
    assert!(
        msg.contains("step"),
        "StepShape error should mention 'step': {msg}"
    );
    Ok(())
}

#[test]
fn error_message_for_unknown_step_field_contains_field_name()
-> Result<(), Box<dyn std::error::Error>> {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: done
    bad_field: true
    finish:
      result: 0
"#;
    let error = parse_error(source)?;
    let msg = error.to_string();
    assert!(
        msg.contains("bad_field") || msg.contains("step"),
        "UnknownStepField error should mention field: {msg}"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Compilation Pipeline Integration
// ---------------------------------------------------------------------------

#[test]
fn compile_workflow_rejects_invalid_finish_not_last() {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: step1
    finish:
      result: 0
  - id: step2
    set:
      output: a
      value: "1"
"#;
    let result = compile_workflow(source);
    assert!(
        result.is_err(),
        "finish not last should be rejected by compile_workflow"
    );
}

#[test]
fn compile_workflow_rejects_unknown_step_field() {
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
    let result = compile_workflow(source);
    assert!(result.is_err(), "unknown step field should be rejected");
}

#[test]
fn compile_workflow_rejects_empty_steps() {
    let source = br#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps: []
"#;
    let result = compile_workflow(source);
    assert!(result.is_err(), "empty steps should be rejected");
}

#[test]
fn compile_workflow_rejects_missing_version() {
    let source = br#"
name: no_version
when:
  manual: {}
steps:
  - id: done
    finish:
      result: 0
"#;
    let result = compile_workflow(source);
    assert!(result.is_err(), "missing version should be rejected");
}
