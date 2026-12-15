use velvet_ballistics_workspace_tests::ensure;

use vb_compile::compile_workflow;
use vb_core::CompiledWorkflow;

fn compile_f1_workflow(source: &str) -> Result<CompiledWorkflow, String> {
    compile_workflow(source.as_bytes())
        .map_err(|error| format!("F1 canonical source compilation failed: {error:?}"))
}

#[test]
fn test_forward_reference_to_later_output() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let yaml = "version: velvet-ballistics/v1\nname: forward_output\nwhen: { manual: {} }\nsteps:\n  - id: s1\n    set: { output: x, value: \"$y_out\" }\n  - id: s2\n    set: { output: y_out, value: \"10\" }\n  - id: s3\n    finish: { result: 1 }\n";

    let result = compile_f1_workflow(yaml);
    match result {
        Err(errors) => {
            ensure!(
                errors.contains("UnknownReferenceName"),
                "expected UnknownReferenceName error, got: {errors}"
            )?;
            ensure!(
                errors.contains("y_out"),
                "expected error to reference 'y_out', got: {errors}"
            )?;
        }
        Ok(_) => return Err("expected compile error for forward output reference".into()),
    }

    Ok(())
}

#[test]
fn test_explicit_step_id_forward_reference() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    let yaml = "version: velvet-ballistics/v1\nname: forward_step_id\nwhen: { manual: {} }\nsteps:\n  - id: s1\n    set: { output: x, value: \"$step.s2\" }\n  - id: s2\n    set: { output: y_out, value: \"10\" }\n  - id: s3\n    finish: { result: 1 }\n";

    let result = compile_f1_workflow(yaml);
    match result {
        Err(errors) => {
            ensure!(
                errors.contains("UnknownReferenceName"),
                "expected UnknownReferenceName error, got: {errors}"
            )?;
            ensure!(
                errors.contains("s2"),
                "expected error to reference 's2', got: {errors}"
            )?;
        }
        Ok(_) => return Err("expected compile error for forward step-id reference".into()),
    }

    Ok(())
}

#[test]
fn test_self_reference_explicit_step_id() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let yaml = "version: velvet-ballistics/v1\nname: self_step_id\nwhen: { manual: {} }\nsteps:\n  - id: s1\n    set: { output: x, value: \"$step.s1\" }\n  - id: s2\n    finish: { result: 1 }\n";

    let result = compile_f1_workflow(yaml);
    match result {
        Err(errors) => {
            ensure!(
                errors.contains("UnknownReferenceName"),
                "expected UnknownReferenceName error, got: {errors}"
            )?;
            ensure!(
                errors.contains("s1"),
                "expected error to reference 's1', got: {errors}"
            )?;
        }
        Ok(_) => return Err("expected compile error for self-reference via step-id".into()),
    }

    Ok(())
}

#[test]
fn test_unknown_reference_precedes_type_error()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let yaml = "version: velvet-ballistics/v1\nname: precedence\nwhen: { manual: {} }\nsteps:\n  - id: s1\n    set: { output: x, value: \"$unknown + 1\" }\n  - id: s2\n    finish: { result: 1 }\n";

    let result = compile_f1_workflow(yaml);
    match result {
        Err(errors) => {
            ensure!(
                errors.contains("UnknownReferenceName") || errors.contains("unknown"),
                "expected UnknownReferenceName or 'unknown' in error, got: {errors}"
            )?;
            ensure!(
                !errors.contains("type")
                    && !errors.contains("Type")
                    && !errors.contains("incompatible")
                    && !errors.contains("i64")
                    && !errors.contains("I64"),
                "expected reference error, not type error: {errors}"
            )?;
        }
        Ok(_) => return Err("expected compile error for unknown reference in expression".into()),
    }

    Ok(())
}
