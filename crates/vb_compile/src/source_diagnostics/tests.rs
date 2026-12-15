use super::{CompileError, DiagnosticSpan, YamlError, diagnose, diagnose_yaml};

#[test]
fn compile_error_locates_bad_version_without_echoing_value() -> Result<(), String> {
    let source = b"name: job\nversion: private-token\nwhen: {manual: {}}\nsteps:\n  - id: done\n    finish: {result: '1'}\n";
    let Err(errors) = crate::compile_workflow(source) else {
        return Err("invalid version accepted".into());
    };
    let reports = diagnose(source, errors.as_slice());
    let diagnostic = reports
        .iter()
        .find(|d| d.code == "INVALID_VERSION")
        .ok_or("missing version error")?;
    check_assert_eq!(diagnostic.path, "$.version");
    check_assert_eq!(
        diagnostic.span,
        DiagnosticSpan {
            line_start: 2,
            column_start: 10,
            line_end: 2,
            column_end: 22
        }
    );
    check_assert_eq!(diagnostic.repair.kind, "set_value");
    check_assert_eq!(
        diagnostic.repair.value.as_deref(),
        Some("velvet-ballistics/v1")
    );
    check_condition!(!diagnostic.message.is_empty());
    check_condition!(!format!("{diagnostic:?}").contains("private-token"));
    Ok(())
}

#[test]
fn repeated_fields_use_the_correct_step_and_unicode_columns() -> Result<(), String> {
    let source =
        "steps:\n  - id: first\n    set: {value: café}\n  - id: latter\n    set: {value: café}\n";
    let errors = [
        CompileError::StepFieldShape {
            step: 1,
            field: "set.value",
            expected: "integer",
        },
        CompileError::MissingStepField {
            step: 0,
            field: "set.output",
        },
    ];
    let diagnostics = diagnose(source.as_bytes(), &errors);
    let [bad, missing] = diagnostics.as_slice() else {
        return Err("diagnostic count".into());
    };
    check_assert_eq!(bad.path, "$.steps[1].set.value");
    check_assert_eq!(
        bad.span,
        DiagnosticSpan {
            line_start: 5,
            column_start: 18,
            line_end: 5,
            column_end: 21
        }
    );
    check_assert_eq!(bad.repair.value.as_deref(), Some("integer"));
    check_assert_eq!(missing.path, "$.steps[0].set");
    check_assert_eq!(missing.repair.path, "$.steps[0].set.output");
    check_assert_eq!(missing.repair.kind, "add_field");
    check_assert_eq!(missing.span.line_start, 3);
    Ok(())
}

#[test]
fn yaml_errors_retain_positions_but_not_source_or_parser_details() {
    let error = YamlError::ParseError {
        line: 3,
        reason: "private-token".into(),
    };
    let diagnostic = diagnose_yaml(b"a: [\nb: 2\n", &error);
    assert_eq!(diagnostic.span.line_start, 3);
    assert_eq!(diagnostic.repair.kind, "fix_structure");
    assert!(!format!("{diagnostic:?}").contains("private-token"));
    let invalid = diagnose_yaml(&[0xff], &YamlError::UnsupportedEncoding);
    assert_eq!(invalid.path, "$");
    assert_eq!(
        invalid.span,
        DiagnosticSpan {
            line_start: 1,
            column_start: 1,
            line_end: 1,
            column_end: 1
        }
    );
}
