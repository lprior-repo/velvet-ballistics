use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use vb_compile::YamlError;
use vb_core::diagnostic::{HasSymbolicCode, SymbolicCode};
use vb_core::errors::CoreError;
use vb_core::ids::StepIdx;
use vb_runtime::RuntimeError;
use vb_storage::JournalError;
use vb_validate::ValidationError;

#[test]
fn e2e_yaml_duplicate_key_chain() {
    let error = YamlError::DuplicateKey {
        key: Box::<str>::from("steps"),
    };

    let code = error.code();

    assert_eq!(code.as_str(), "DUPLICATE_KEY");
    assert_eq!(format!("{code}"), "DUPLICATE_KEY");

    let reconstructed = SymbolicCode::from_static(code.as_str());
    assert_eq!(
        reconstructed,
        Some(code),
        "DUPLICATE_KEY must be registered"
    );
}

#[test]
fn e2e_yaml_forbidden_feature_chain() {
    let error = YamlError::ForbiddenFeature { detail: "anchor" };
    let code = error.code();
    assert_eq!(code.as_str(), "FORBIDDEN_YAML_FEATURE");
    assert_eq!(format!("{code}"), "FORBIDDEN_YAML_FEATURE");
}

#[test]
fn e2e_yaml_missing_required_field_chain() {
    let error = YamlError::EmptySource;
    let code = error.code();
    assert_eq!(code.as_str(), "MISSING_REQUIRED_FIELD");
}

#[test]
fn e2e_yaml_type_mismatch_chain() {
    let error = YamlError::FieldShape {
        field: "steps",
        expected: "array",
    };
    let code = error.code();
    assert_eq!(code.as_str(), "TYPE_MISMATCH");
}

#[test]
fn e2e_yaml_payload_too_large_chain() {
    let error = YamlError::SourceTooLarge {
        size: 10_000_000,
        max: 1_000_000,
    };
    let code = error.code();
    assert_eq!(code.as_str(), "PAYLOAD_TOO_LARGE");
}

#[test]
fn e2e_yaml_limit_exceeded_chain() {
    let error = YamlError::NestingTooDeep { depth: 65, max: 64 };
    let code = error.code();
    assert_eq!(code.as_str(), "LIMIT_EXCEEDED");
}

#[test]
fn e2e_validation_error_to_diagnostic_chain() {
    let error = &ValidationError::DuplicateKey;

    use vb_core::diagnostic::DiagnosticCode;
    let dc: DiagnosticCode = vb_validate::diagnostic::error_code(error);

    assert_eq!(dc.code(), 0x0101);

    assert_eq!(
        dc.symbolic_code().map(SymbolicCode::as_str),
        Some("DUPLICATE_KEY")
    );
}

#[test]
fn e2e_validation_error_code_type_mismatch_chain() {
    let error = &ValidationError::TypeMismatch {
        expected: "integer".into(),
        found: "string".into(),
    };
    let dc = vb_validate::diagnostic::error_code(error);
    assert_eq!(dc.code(), 0x0407);
    assert_eq!(
        dc.symbolic_code().map(SymbolicCode::as_str),
        Some("TYPE_MISMATCH")
    );
}

#[test]
fn e2e_validation_error_code_diagnostic_full_chain() {
    let error = &ValidationError::MissingRequiredField {
        field: "steps".into(),
    };
    use vb_core::diagnostic::Diagnostic;
    let diagnostic: Diagnostic = vb_validate::diagnostic::diagnostic_from_error(error);

    assert_eq!(diagnostic.numeric_code.code(), 0x0105);
    assert!(
        diagnostic
            .message
            .as_ref()
            .contains("missing required field")
    );
    assert!(diagnostic.message.as_ref().contains("steps"));
    assert_eq!(diagnostic.severity, vb_core::diagnostic::Severity::Error);
}

#[test]
fn e2e_core_error_chain() {
    let error = CoreError::InvalidProgramCounter {
        step: StepIdx::new(42),
    };
    let code = HasSymbolicCode::symbolic_code(&error);
    assert_eq!(code.as_str(), "INVALID_PROGRAM_COUNTER");
    assert_eq!(format!("{code}"), "INVALID_PROGRAM_COUNTER");

    let reconstructed = SymbolicCode::from_static(code.as_str());
    assert_eq!(reconstructed, Some(code));
}

#[test]
fn e2e_runtime_error_chain() {
    let error = RuntimeError::RunNotFound;
    let code = HasSymbolicCode::symbolic_code(&error);
    assert_eq!(code.as_str(), "RUN_NOT_FOUND");
}

#[test]
fn e2e_journal_error_chain() {
    let error = JournalError::KeyCapacity;
    let code = HasSymbolicCode::symbolic_code(&error);
    assert_eq!(code.as_str(), "JOURNAL_KEY_CAPACITY");
}

#[test]
fn e2e_symbolic_to_numeric_to_symbolic_round_trip() -> Result<(), Box<dyn std::error::Error>> {
    use vb_core::diagnostic::{CODE_REGISTRY, numeric_to_symbolic};

    let mut seen: Vec<&str> = Vec::new();
    for entry in CODE_REGISTRY {
        if seen.contains(&entry.symbolic) {
            continue;
        }
        seen.push(entry.symbolic);

        let code = SymbolicCode::from_static(entry.symbolic)
            .ok_or_else(|| format!("symbolic code '{}' must be registered", entry.symbolic))?;
        let num = code.numeric_code().ok_or_else(|| {
            format!(
                "registered code '{}' must have numeric code",
                entry.symbolic
            )
        })?;
        let back_str = numeric_to_symbolic(num).ok_or_else(|| {
            format!(
                "numeric_to_symbolic({num:#06X}) should return Some for '{}'",
                entry.symbolic
            )
        })?;
        let reconstructed = SymbolicCode::from_static(back_str);
        ensure!(
            reconstructed.is_some(),
            "from_static('{back_str}') should return Some"
        )?;
    }
    Ok(())
}

#[test]
fn e2e_diagnostic_code_display_formats_correctly() -> Result<(), Box<dyn std::error::Error>> {
    use core::str::FromStr;
    use vb_core::diagnostic::DiagnosticCode;

    let inputs: &[(&str, &str)] = &[
        ("E0101", "E0101"),
        ("E0203", "E0203"),
        ("E0305", "E0305"),
        ("E0407", "E0407"),
        ("E0501", "E0501"),
        ("E0601", "E0601"),
        ("E1001", "E1001"),
        ("E1102", "E1102"),
        ("E1201", "E1201"),
        ("E1304", "E1304"),
        ("E1406", "E1406"),
        ("E1506", "E1506"),
        ("E2001", "E2001"),
        ("E2010", "E2010"),
        ("E2070", "E2070"),
    ];

    for (input, expected) in inputs {
        let dc = DiagnosticCode::from_str(input)
            .map_err(|err| format!("failed to parse DiagnosticCode '{input}': {err:?}"))?;
        try_assert_eq!(
            format!("{dc}"),
            *expected,
            "Display for {input} should be {expected}"
        )?;
    }
    Ok(())
}
