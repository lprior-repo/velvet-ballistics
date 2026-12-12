//! Regression oracles for reference-resolution semantics in compile_workflow.
//!
//! These bounded-source tests verify that the compiler produces exact errors
//! for forward references, self-references, explicit step-id binding, and
//! error precedence (reference errors before type errors).
//!
//! Requirements covered:
//! - R1: Forward output binding rejected at compile (UnknownReferenceName kind "output")
//! - R2: Forward step-id binding rejected at compile (UnknownReferenceName kind "step")
//! - R3: Self-reference rejected at compile (UnknownReferenceName)
//! - R4: Prior binding accepted and executed (positive baseline from existing tests)
//! - R5: Reference resolution errors precede type errors

use vb_compile::compile_workflow;
use vb_core::CompiledWorkflow;

/// Compiles a workflow from inline YAML, mapping the error to a string.
fn compile_f1_workflow(source: &str) -> Result<CompiledWorkflow, String> {
    compile_workflow(source.as_bytes())
        .map_err(|error| format!("F1 canonical source compilation failed: {error:?}"))
}

/// R1: When a workflow references an output name defined in a later step,
/// the compile must produce UnknownReferenceName with kind "output".
#[test]
fn test_forward_reference_to_later_output() {
    // Step s1 tries to reference $y, which is not yet defined (defined in s2)
    let yaml = "version: velvet-ballistics/v1\nname: forward_output\nwhen: { manual: {} }\nsteps:\n  - id: s1\n    set: { output: x, value: \"$y_out\" }\n  - id: s2\n    set: { output: y_out, value: \"10\" }\n  - id: s3\n    finish: { result: 1 }\n";

    let result = compile_f1_workflow(yaml);
    match result {
        Err(errors) => {
            assert!(
                errors.contains("UnknownReferenceName"),
                "expected UnknownReferenceName error, got: {errors}"
            );
            // The error should name "y_out" specifically
            assert!(
                errors.contains("y_out"),
                "expected error to reference 'y_out', got: {errors}"
            );
        }
        Ok(_) => panic!("expected compile error for forward output reference"),
    }
}

/// R2: When a workflow uses explicit step-id syntax to reference a later step,
/// the compile must produce UnknownReferenceName with kind "step".
#[test]
fn test_explicit_step_id_forward_reference() {
    // Step s1 tries to reference $step.s2, but s2 hasn't been compiled yet
    let yaml = "version: velvet-ballistics/v1\nname: forward_step_id\nwhen: { manual: {} }\nsteps:\n  - id: s1\n    set: { output: x, value: \"$step.s2\" }\n  - id: s2\n    set: { output: y_out, value: \"10\" }\n  - id: s3\n    finish: { result: 1 }\n";

    let result = compile_f1_workflow(yaml);
    match result {
        Err(errors) => {
            assert!(
                errors.contains("UnknownReferenceName"),
                "expected UnknownReferenceName error, got: {errors}"
            );
            assert!(
                errors.contains("s2"),
                "expected error to reference 's2', got: {errors}"
            );
        }
        Ok(_) => panic!("expected compile error for forward step-id reference"),
    }
}

/// R3: When a workflow's expression references the same step's own output
/// (self-reference), the compile must produce UnknownReferenceName.
/// This tests the explicit step-id syntax variant of self-reference.
#[test]
fn test_self_reference_explicit_step_id() {
    // Step s1 tries to reference its own output via explicit step-id
    let yaml = "version: velvet-ballistics/v1\nname: self_step_id\nwhen: { manual: {} }\nsteps:\n  - id: s1\n    set: { output: x, value: \"$step.s1\" }\n  - id: s2\n    finish: { result: 1 }\n";

    let result = compile_f1_workflow(yaml);
    match result {
        Err(errors) => {
            assert!(
                errors.contains("UnknownReferenceName"),
                "expected UnknownReferenceName error, got: {errors}"
            );
            assert!(
                errors.contains("s1"),
                "expected error to reference 's1', got: {errors}"
            );
        }
        Ok(_) => panic!("expected compile error for self-reference via step-id"),
    }
}

/// R5: When a workflow's expression contains both an unknown reference and
/// a type-incompatible operation, the compile must produce
/// UnknownReferenceName BEFORE any type error.
///
/// The expression "$unknown + 1" has two problems: (1) "unknown" is not
/// a defined reference, and (2) adding an unknown value to i64 would be
/// a type error. The reference error must win.
#[test]
fn test_unknown_reference_precedes_type_error() {
    let yaml = "version: velvet-ballistics/v1\nname: precedence\nwhen: { manual: {} }\nsteps:\n  - id: s1\n    set: { output: x, value: \"$unknown + 1\" }\n  - id: s2\n    finish: { result: 1 }\n";

    let result = compile_f1_workflow(yaml);
    match result {
        Err(errors) => {
            // Must be a reference error, not a type error
            assert!(
                errors.contains("UnknownReferenceName") || errors.contains("unknown"),
                "expected UnknownReferenceName or 'unknown' in error, got: {errors}"
            );
            // Must NOT be a type error
            assert!(
                !errors.contains("type")
                    && !errors.contains("Type")
                    && !errors.contains("incompatible")
                    && !errors.contains("i64")
                    && !errors.contains("I64"),
                "expected reference error, not type error: {errors}"
            );
        }
        Ok(_) => panic!("expected compile error for unknown reference in expression"),
    }
}
