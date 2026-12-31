use vb_compile::{CompileError, compile_workflow};

use crate::vb_f1_scalar_do_support::compile_f1_workflow;

#[test]
fn test_duplicate_output_name_error() -> Result<(), String> {
    let yaml = "version: velvet-ballistics/v1\nname: dup\nwhen: { manual: {} }\nsteps:\n  - id: s1\n    set: { output: x, value: \"1\" }\n  - id: s2\n    set: { output: x, value: \"2\" }\n  - id: s3\n    finish: { result: 0 }\n";
    match compile_workflow(yaml.as_bytes()) {
        Err(errors) => {
            for e in errors.0.iter() {
                if let CompileError::DuplicateOutputName { name } = e
                    && &**name == "x"
                {
                    return Ok(());
                }
            }
            Err(format!("expected DuplicateOutputName(x), got: {errors:?}"))
        }
        Ok(_) => Err("expected compile error for duplicate output name, got success".to_owned()),
    }
}

#[test]
fn test_undefined_name_reference_error() -> Result<(), String> {
    let yaml = "version: velvet-ballistics/v1\nname: undef\nwhen: { manual: {} }\nsteps:\n  - id: s1\n    set: { output: x, value: \"1\" }\n  - id: s2\n    finish: { result: \"missing\" }\n";
    match compile_workflow(yaml.as_bytes()) {
        Err(errors) => {
            for e in errors.0.iter() {
                if let CompileError::UnknownOutputName { name } = e
                    && &**name == "missing"
                {
                    return Ok(());
                }
            }
            Err(format!(
                "expected UnknownOutputName(missing), got: {errors:?}"
            ))
        }
        Ok(_) => Err("expected compile error for undefined name, got success".to_owned()),
    }
}

#[test]
fn test_forward_reference_error() -> Result<(), String> {
    let yaml = "version: velvet-ballistics/v1\nname: fwd\nwhen: { manual: {} }\nsteps:\n  - id: s1\n    set: { output: x, value: \"$future\" }\n  - id: future\n    set: { output: result_y, value: \"1\" }\n  - id: s3\n    finish: { result: 0 }\n";
    match compile_workflow(yaml.as_bytes()) {
        Err(errors) => {
            for e in errors.0.iter() {
                if let CompileError::UnknownReferenceName {
                    reference, name, ..
                } = e
                    && &**name == "future"
                    && &**reference == "$future"
                {
                    return Ok(());
                }
            }
            Err(format!(
                "expected UnknownReferenceName for future, got: {errors:?}"
            ))
        }
        Ok(_) => Err("expected compile error for forward reference, got success".to_owned()),
    }
}

#[test]
fn test_self_reference_error() -> Result<(), String> {
    let yaml = "version: velvet-ballistics/v1\nname: selfref\nwhen: { manual: {} }\nsteps:\n  - id: s1\n    set: { output: x, value: \"$x\" }\n  - id: s2\n    finish: { result: 0 }\n";
    match compile_workflow(yaml.as_bytes()) {
        Err(errors) => {
            for e in errors.0.iter() {
                if let CompileError::UnknownReferenceName {
                    reference, name, ..
                } = e
                    && &**name == "x"
                    && &**reference == "$x"
                {
                    return Ok(());
                }
            }
            Err(format!(
                "expected UnknownReferenceName for x, got: {errors:?}"
            ))
        }
        Ok(_) => Err("expected compile error for self reference, got success".to_owned()),
    }
}

#[test]
fn test_ambiguous_bare_name_error() -> Result<(), String> {
    let yaml = "version: velvet-ballistics/v1\nname: ambig\nwhen: { manual: {} }\nsteps:\n  - id: conflict\n    set: { output: left, value: \"1\" }\n  - id: second\n    set: { output: conflict, value: \"2\" }\n  - id: third\n    set: { output: result, value: \"$conflict\" }\n  - id: s4\n    finish: { result: 0 }\n";
    match compile_workflow(yaml.as_bytes()) {
        Err(errors) => {
            for e in errors.0.iter() {
                if let CompileError::ExpressionLoweringUnsupported { feature } = e
                    && (feature.contains("ambiguous") || feature.contains("Ambiguous"))
                {
                    return Ok(());
                }
            }
            Err(format!(
                "expected ExpressionLoweringUnsupported for ambiguous, got: {errors:?}"
            ))
        }
        Ok(_) => {
            Err("expected compile error for ambiguous/duplicate reference, got success".to_owned())
        }
    }
}

#[test]
fn test_step_prefix_disambiguates_to_step() -> Result<(), String> {
    let yaml = "version: velvet-ballistics/v1\nname: disambig\nwhen: { manual: {} }\nsteps:\n  - id: conflict\n    set: { output: left, value: \"41\" }\n  - id: second\n    set: { output: conflict, value: \"43\" }\n  - id: third\n    set: { output: result, value: \"$step.conflict\" }\n  - id: s4\n    finish: { result: \"$result\" }\n";
    let mut run = crate::vb_f1_scalar_do_support::F1SourceRun::new(yaml)?;
    crate::vb_f1_scalar_do_support::assert_finished_with_value(
        &mut run,
        vb_core::value::SlotValue::I64(41),
    )
}

#[test]
fn test_invalid_action_id_negative() -> Result<(), String> {
    let yaml = "version: velvet-ballistics/v1\nname: inv\nwhen: { manual: {} }\nsteps:\n  - id: s1\n    set: { output: x, value: \"1\" }\n  - id: s2\n    do: { action: \"-1\", input: \"0\" }\n  - id: s3\n    finish: { result: 0 }\n";
    match compile_workflow(yaml.as_bytes()) {
        Err(errors) => {
            for e in errors.0.iter() {
                if let CompileError::StepFieldShape { field, .. } = e
                    && *field == "action"
                {
                    return Ok(());
                }
            }
            Err(format!("expected StepFieldShape(action), got: {errors:?}"))
        }
        Ok(_) => Err("expected compile error for invalid action ID, got success".to_owned()),
    }
}

#[test]
fn test_invalid_action_id_too_large() -> Result<(), String> {
    let yaml = "version: velvet-ballistics/v1\nname: invlarge\nwhen: { manual: {} }\nsteps:\n  - id: s1\n    set: { output: x, value: \"1\" }\n  - id: s2\n    do: { action: \"70000\", input: \"0\" }\n  - id: s3\n    finish: { result: 0 }\n";
    match compile_workflow(yaml.as_bytes()) {
        Err(errors) => {
            for e in errors.0.iter() {
                if let CompileError::StepFieldShape { field, .. } = e
                    && *field == "action"
                {
                    return Ok(());
                }
            }
            Err(format!(
                "expected PrimitiveLoweringLimitExceeded(action), got: {errors:?}"
            ))
        }
        Ok(_) => Err("expected compile error for large action ID, got success".to_owned()),
    }
}

#[test]
fn negative_action_input_is_a_literal() -> Result<(), String> {
    let yaml = "version: velvet-ballistics/v1\nname: invslot\nwhen: { manual: {} }\nsteps:\n  - id: s1\n    set: { output: x, value: \"1\" }\n  - id: s2\n    do: { action: \"1\", input: \"-1\" }\n  - id: s3\n    finish: { result: 0 }\n";
    let parts = compile_workflow(yaml.as_bytes())
        .map_err(|e| format!("{e:?}"))?
        .to_parts();
    let input = parts
        .nodes
        .iter()
        .find_map(|node| match node.kind {
            vb_core::CompiledNodeKind::Do { input, .. } => Some(input),
            _ => None,
        })
        .ok_or("missing Do")?;
    let literal = parts.nodes.iter().find_map(|node| match node.kind {
        vb_core::CompiledNodeKind::SetConst { value } if node.output.slot() == Some(input) => {
            parts.constants.get(value.as_usize())
        }
        _ => None,
    });
    if literal != Some(&vb_core::ConstValue::I64(-1)) {
        return Err(format!(
            "negative literal was not bound to action input: {literal:?}"
        ));
    }
    Ok(())
}

#[test]
fn test_finish_expression_not_supported() -> Result<(), String> {
    let yaml = "version: velvet-ballistics/v1\nname: finishexpr\nwhen: { manual: {} }\nsteps:\n  - id: s1\n    set: { output: x, value: \"1\" }\n  - id: s2\n    finish: { result: \"x + 1\" }\n";
    match compile_f1_workflow(yaml) {
        Err(_) => Ok(()),
        Ok(_) => Err("expected compile error for finish expression, got success".to_owned()),
    }
}

#[test]
fn test_scalar_type_error_bool_plus_i64() -> Result<(), String> {
    let yaml = "version: velvet-ballistics/v1\nname: typeerr\nwhen: { manual: {} }\nsteps:\n  - id: s1\n    set: { output: x, value: \"true\" }\n  - id: s2\n    set: { output: result, value: \"$x + 2\" }\n  - id: s3\n    finish: { result: 1 }\n";
    match compile_f1_workflow(yaml) {
        Err(msg)
            if msg.contains("type")
                || msg.contains("Type")
                || msg.contains("incompatible")
                || msg.contains("bool")
                || msg.contains("Bool") =>
        {
            Ok(())
        }
        Err(msg) => Err(format!("expected scalar type error, got: {msg}")),
        Ok(_) => Err("expected compile error for bool + i64, got success".to_owned()),
    }
}
