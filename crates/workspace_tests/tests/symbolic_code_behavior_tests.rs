#![forbid(unsafe_code)]

use vb_compile::YamlError;
use vb_core::diagnostic::{HasSymbolicCode, SymbolicCode};
use vb_core::errors::CoreError;
use vb_core::ids::{SlotIdx, StepIdx};
use vb_runtime::RuntimeError;
use vb_storage::JournalError;
use vb_validate::ValidationError;

#[test]
fn validation_error_code_returns_symbolic_duplicate_key() {
    let code = ValidationError::DuplicateKey.code();
    assert_eq!(code.as_str(), "DUPLICATE_KEY");
    assert_eq!(code.numeric_code(), Some(0x0101));
}

#[test]
fn validation_error_code_returns_symbolic_missing_required_field() {
    let code = ValidationError::MissingRequiredField {
        field: "version".into(),
    }
    .code();
    assert_eq!(code.as_str(), "MISSING_REQUIRED_FIELD");
    assert_eq!(code.numeric_code(), Some(0x0105));
}

#[test]
fn validation_error_code_returns_symbolic_type_mismatch() {
    let code = ValidationError::TypeMismatch {
        expected: "a".into(),
        found: "b".into(),
    }
    .code();
    assert_eq!(code.as_str(), "TYPE_MISMATCH");
    assert_eq!(code.numeric_code(), Some(0x0407));
}

#[test]
fn validation_error_code_returns_symbolic_gate_verifier() {
    let code = ValidationError::ExpressionStackExceeded {
        declared: 65,
        limit: 64,
    }
    .code();
    assert_eq!(code.as_str(), "EXPRESSION_STACK_EXCEEDED");
    assert_eq!(code.numeric_code(), Some(0x0501));
}

#[test]
fn validation_error_code_returns_symbolic_contract_discovery() {
    let code = ValidationError::MissingSchemaVersion.code();
    assert_eq!(code.as_str(), "MISSING_SCHEMA_VERSION");
    assert_eq!(code.numeric_code(), Some(0x0601));
}

#[test]
fn compile_error_code_returns_symbolic_not_str() {
    fn _assert_symbolic_code_type<F: Fn() -> SymbolicCode>(_f: F) {}
    let error = vb_compile::CompileError::EmptySource;
    let code: SymbolicCode = error.code();
    _assert_symbolic_code_type(|| code);
    assert_eq!(code.as_str(), "MISSING_REQUIRED_FIELD");
    assert_eq!(code.numeric_code(), Some(0x0105));
}

#[test]
fn yaml_error_code_duplicate_key() {
    let error = YamlError::DuplicateKey { key: "test".into() };
    let code = error.code();
    assert_eq!(code.as_str(), "DUPLICATE_KEY");
}

#[test]
fn yaml_error_code_forbidden_feature() {
    let error = YamlError::ForbiddenFeature { detail: "test" };
    let code = error.code();
    assert_eq!(code.as_str(), "FORBIDDEN_YAML_FEATURE");
}

#[test]
fn yaml_error_code_missing_required_field() {
    let error = YamlError::EmptySource;
    let code = error.code();
    assert_eq!(code.as_str(), "MISSING_REQUIRED_FIELD");
}

#[test]
fn yaml_error_code_type_mismatch() {
    let error = YamlError::FieldShape {
        field: "x",
        expected: "y",
    };
    let code = error.code();
    assert_eq!(code.as_str(), "TYPE_MISMATCH");
}

#[test]
fn yaml_error_code_limit_exceeded() {
    let error = YamlError::NestingTooDeep { depth: 64, max: 63 };
    let code = error.code();
    assert_eq!(code.as_str(), "LIMIT_EXCEEDED");
}

#[test]
fn yaml_error_code_unknown_field() {
    let error = YamlError::UnknownField {
        field: "extra".into(),
    };
    let code = error.code();
    assert_eq!(code.as_str(), "UNKNOWN_TOP_LEVEL_FIELD");
}

#[test]
fn yaml_error_code_payload_too_large() {
    let error = YamlError::SourceTooLarge {
        size: 1024,
        max: 512,
    };
    let code = error.code();
    assert_eq!(code.as_str(), "PAYLOAD_TOO_LARGE");
}

#[test]
fn yaml_error_code_unsupported_trigger() {
    let error = YamlError::UnsupportedTrigger { trigger: "cron" };
    let code = error.code();
    assert_eq!(code.as_str(), "UNSUPPORTED_TRIGGER");
}

#[test]
fn core_error_symbolic_code_invalid_program_counter() {
    let error = CoreError::InvalidProgramCounter {
        step: StepIdx::new(5),
    };
    let code = error.symbolic_code();
    assert_eq!(code.as_str(), "INVALID_PROGRAM_COUNTER");
}

#[test]
fn core_error_symbolic_code_type_mismatch() {
    let error = CoreError::TypeMismatch {
        expected: "u64".into(),
        found: "string".into(),
    };
    let code = error.symbolic_code();
    assert_eq!(code.as_str(), "CORE_TYPE_MISMATCH");
}

#[test]
fn core_error_symbolic_code_budget_exceeded() {
    let error = CoreError::BudgetExceeded {
        budget: "cpu".into(),
        limit: 100,
    };
    let code = error.symbolic_code();
    assert_eq!(code.as_str(), "BUDGET_EXCEEDED");
}

#[test]
fn core_error_all_symbolic_codes_are_registered() {
    let errors: Vec<CoreError> = vec![
        CoreError::InvalidProgramCounter {
            step: StepIdx::new(0),
        },
        CoreError::SlotOutOfBounds {
            slot: SlotIdx::new(0),
        },
        CoreError::DivisionByZero,
        CoreError::StepBudgetExhausted,
        CoreError::QueueFull,
        CoreError::AllocationFailed,
        CoreError::NonFiniteNumber,
    ];
    for error in &errors {
        let code = error.symbolic_code();
        let reconstructed = SymbolicCode::from_static(code.as_str());
        assert!(
            reconstructed.is_some(),
            "CoreError symbolic code '{}' should be registered",
            code.as_str()
        );
    }
}

#[test]
fn runtime_error_symbolic_code_queue_full() {
    let code = RuntimeError::QueueFull.symbolic_code();
    assert_eq!(code.as_str(), "QUEUE_FULL");
}

#[test]
fn runtime_error_symbolic_code_run_not_found() {
    let code = RuntimeError::RunNotFound.symbolic_code();
    assert_eq!(code.as_str(), "RUN_NOT_FOUND");
}

#[test]
fn runtime_error_all_symbolic_codes_are_registered() {
    let errors: Vec<RuntimeError> = vec![
        RuntimeError::QueueFull,
        RuntimeError::RunNotFound,
        RuntimeError::UnsupportedOperation {
            operation: "test".into(),
        },
        RuntimeError::ShutdownInProgress,
        RuntimeError::JournalPoisoned,
        RuntimeError::FramePoolUnavailable,
        RuntimeError::EncodeFailed,
        RuntimeError::MigrateSelf,
    ];
    for error in &errors {
        let code = error.symbolic_code();
        let reconstructed = SymbolicCode::from_static(code.as_str());
        assert!(
            reconstructed.is_some(),
            "RuntimeError symbolic code '{}' should be registered",
            code.as_str()
        );
    }
}

#[test]
fn journal_error_symbolic_code_key_capacity() {
    let code = JournalError::KeyCapacity.symbolic_code();
    assert_eq!(code.as_str(), "JOURNAL_KEY_CAPACITY");
}

#[test]
fn journal_error_symbolic_code_queue_full() {
    let code = JournalError::QueueFull.symbolic_code();
    assert_eq!(code.as_str(), "JOURNAL_QUEUE_FULL");
}

#[test]
fn journal_error_all_symbolic_codes_are_registered() {
    let errors: Vec<JournalError> = vec![
        JournalError::KeyCapacity,
        JournalError::QueueFull,
        JournalError::WriteLockPoisoned,
        JournalError::WrongRun {
            expected: vb_core::ids::RunId::new(1),
            actual: vb_core::ids::RunId::new(2),
        },
        JournalError::UnexpectedEof,
        JournalError::PostcardDecodeFailed(postcard::Error::DeserializeBadVarint),
    ];
    for error in &errors {
        let code = error.symbolic_code();
        let reconstructed = SymbolicCode::from_static(code.as_str());
        assert!(
            reconstructed.is_some(),
            "JournalError symbolic code '{}' should be registered",
            code.as_str()
        );
    }
}

#[test]
fn has_symbolic_code_implemented_by_validation_error() {
    let error = ValidationError::DuplicateKey;
    let code: SymbolicCode = HasSymbolicCode::symbolic_code(&error);
    assert_eq!(code.as_str(), "DUPLICATE_KEY");
}

#[test]
fn has_symbolic_code_implemented_by_yaml_error() {
    let error = YamlError::EmptySource;
    let code: SymbolicCode = HasSymbolicCode::symbolic_code(&error);
    assert_eq!(code.as_str(), "MISSING_REQUIRED_FIELD");
}

#[test]
fn has_symbolic_code_implemented_by_core_error() {
    let code: SymbolicCode = HasSymbolicCode::symbolic_code(&CoreError::DivisionByZero);
    assert_eq!(code.as_str(), "DIVISION_BY_ZERO");
}

#[test]
fn has_symbolic_code_implemented_by_runtime_error() {
    let code: SymbolicCode = HasSymbolicCode::symbolic_code(&RuntimeError::RunNotFound);
    assert_eq!(code.as_str(), "RUN_NOT_FOUND");
}

#[test]
fn has_symbolic_code_implemented_by_journal_error() {
    let code: SymbolicCode = HasSymbolicCode::symbolic_code(&JournalError::KeyCapacity);
    assert_eq!(code.as_str(), "JOURNAL_KEY_CAPACITY");
}

#[test]
fn has_symbolic_code_determinism_validation_error() {
    let error = ValidationError::TypeMismatch {
        expected: "a".into(),
        found: "b".into(),
    };
    let code1 = HasSymbolicCode::symbolic_code(&error);
    let code2 = HasSymbolicCode::symbolic_code(&error);
    assert_eq!(code1, code2);
}

#[test]
fn has_symbolic_code_determinism_core_error() {
    let error = CoreError::SlotOutOfBounds {
        slot: SlotIdx::new(0),
    };
    let code1 = HasSymbolicCode::symbolic_code(&error);
    let code2 = HasSymbolicCode::symbolic_code(&error);
    assert_eq!(code1, code2);
}

#[test]
fn has_symbolic_code_determinism_runtime_error() {
    let error = RuntimeError::MigrateSelf;
    let code1 = HasSymbolicCode::symbolic_code(&error);
    let code2 = HasSymbolicCode::symbolic_code(&error);
    assert_eq!(code1, code2);
}
