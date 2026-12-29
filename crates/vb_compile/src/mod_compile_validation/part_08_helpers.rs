use super::*;
use crate::mod_compile_errors::CompileError;
use saphyr::Yaml;

pub(super) fn validate_together_branches(body: &Yaml<'_>, step: usize) -> Result<(), CompileError> {
    let sequence = required_together_branch_sequence(body, step)?;
    if sequence.is_empty() {
        return Err(CompileError::StepFieldShape {
            step,
            field: "together.branches",
            expected: "at least one branch",
        });
    }
    for branch in sequence {
        validate_together_branch(branch, step)?;
    }
    Ok(())
}

fn required_together_branch_sequence<'a>(
    body: &'a Yaml<'a>,
    step: usize,
) -> Result<&'a saphyr::Sequence<'a>, CompileError> {
    let node = required_step_field(body, step, "branches")?;
    node.as_sequence().ok_or(CompileError::StepFieldShape {
        step,
        field: "together.branches",
        expected: "a sequence of branch mappings",
    })
}

fn validate_together_branch(branch: &Yaml<'_>, step: usize) -> Result<(), CompileError> {
    let mapping = branch.as_mapping().ok_or(CompileError::StepFieldShape {
        step,
        field: "together.branches[]",
        expected: "a mapping",
    })?;
    for (key, _) in mapping {
        reject_unknown_primitive_field(key, step, "together", &["label", "steps"])?;
    }
    required_together_branch_label(branch, step)?;
    validate_together_body_steps(branch, step)
}

fn required_together_branch_label<'a>(
    branch: &'a Yaml<'a>,
    step: usize,
) -> Result<&'a str, CompileError> {
    let node = required_step_field(branch, step, "label")?;
    match node.as_str() {
        Some(label) if !label.is_empty() => Ok(label),
        _ => Err(CompileError::StepFieldShape {
            step,
            field: "together.branches[].label",
            expected: "a non-empty string",
        }),
    }
}

fn validate_together_body_steps(branch: &Yaml<'_>, step: usize) -> Result<(), CompileError> {
    let sequence = required_body_step_sequence(branch, step, "together.branches[].steps")?;
    for body_step in sequence {
        validate_scoped_body_step(body_step, step)?;
    }
    Ok(())
}

pub(super) fn validate_scoped_body_steps(
    body: &Yaml<'_>,
    step: usize,
    field: &'static str,
) -> Result<(), CompileError> {
    let sequence = required_body_step_sequence(body, step, field)?;
    for body_step in sequence {
        validate_scoped_body_step(body_step, step)?;
    }
    Ok(())
}

fn required_body_step_sequence<'a>(
    body: &'a Yaml<'a>,
    step: usize,
    field: &'static str,
) -> Result<&'a saphyr::Sequence<'a>, CompileError> {
    body.as_mapping_get("steps")
        .ok_or(CompileError::MissingStepField { step, field })?
        .as_sequence()
        .ok_or(CompileError::StepFieldShape {
            step,
            field,
            expected: "a sequence",
        })
}

fn validate_scoped_body_step(body_step: &Yaml<'_>, step: usize) -> Result<(), CompileError> {
    let id = required_step_id(body_step, step)?;
    validate_public_name("step id", id)?;
    let StepSpec { primitive, body } =
        super::canonical_guarded_shape::canonical_step_spec(body_step, step)?;
    match primitive {
        StepPrimitive::Set | StepPrimitive::Save => validate_choose_body_set(body, step),
        StepPrimitive::Run | StepPrimitive::Do => {
            validate_choose_body_do(body, step, primitive.as_str())
        }
        _ => validate_nested_primitive(body_step, step, primitive),
    }
}

pub(super) fn validate_nested_primitive(
    body_step: &Yaml<'_>,
    step: usize,
    primitive: StepPrimitive,
) -> Result<(), CompileError> {
    let last = if matches!(primitive, StepPrimitive::Finish) {
        step
    } else {
        step.checked_add(1)
            .ok_or(CompileError::StepIndexOutOfRange { value: step })?
    };
    super::part_03::validate_canonical_phase_zero_step_shape(body_step, step, last)
}
