#![allow(unused_imports)]
use super::*;
use crate::limits::YamlLimits;
use crate::mod_compile_errors::non_string_key_error;
use crate::mod_compile_errors::{CompileError, CompileErrors, SourceMark};
use saphyr::Yaml;
use saphyr_parser::{Event, Parser, Span, StrInput};
use std::collections::HashSet;
use std::str;
use vb_core::{ConstValue, SlotIdx, StepIdx};

#[path = "suspension_shapes.rs"]
mod suspension_shapes;
pub(super) use suspension_shapes::{validate_ask_shape, validate_wait_shape};

impl StepPrimitive {
    pub(crate) fn from_field(field: &str) -> Option<Self> {
        match field {
            "set" => Some(Self::Set),
            "run" => Some(Self::Run),
            "do" => Some(Self::Do),
            "save" => Some(Self::Save),
            "choose" => Some(Self::Choose),
            "for_each" => Some(Self::ForEach),
            "together" | "parallel" => Some(Self::Parallel),
            "collect" => Some(Self::Collect),
            "reduce" | "aggregate" => Some(Self::Aggregate),
            "repeat" => Some(Self::Repeat),
            "wait" => Some(Self::Wait),
            "ask" => Some(Self::Ask),
            "finish" => Some(Self::Finish),
            _ => None,
        }
    }

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Set => "set",
            Self::Run => "run",
            Self::Do => "do",
            Self::Save => "save",
            Self::Choose => "choose",
            Self::ForEach => "for_each",
            Self::Parallel => "parallel",
            Self::Collect => "collect",
            Self::Aggregate => "reduce",
            Self::Repeat => "repeat",
            Self::Wait => "wait",
            Self::Ask => "ask",
            Self::Finish => "finish",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct StepSpec<'a> {
    pub(crate) primitive: StepPrimitive,
    pub(crate) body: &'a Yaml<'a>,
}

pub(crate) fn step_spec<'a>(
    step: &'a Yaml<'a>,
    index: usize,
) -> Result<StepSpec<'a>, CompileError> {
    let Some(mapping) = step.as_mapping() else {
        return Err(CompileError::StepShape { step: index });
    };
    let mut selected = None;

    for (key, body) in mapping {
        let Some(field) = key.as_str() else {
            return Err(CompileError::StepShape { step: index });
        };
        if let Some(primitive) = StepPrimitive::from_field(field) {
            if selected.is_some() {
                return Err(CompileError::MultipleStepPrimitives { step: index });
            }
            selected = Some(StepSpec { primitive, body });
        } else {
            validate_phase_zero_step_metadata(field, body, index)?;
        }
    }

    selected.ok_or(CompileError::MissingStepPrimitive { step: index })
}

pub(crate) fn validate_phase_zero_step_metadata(
    field: &str,
    body: &Yaml<'_>,
    step: usize,
) -> Result<(), CompileError> {
    match field {
        "id" => Ok(()),
        "name" => validate_step_display_name(body, step),
        "if" | "with" | "try_again" | "on_error" | "then" => {
            Err(CompileError::UnsupportedStepControlField {
                step,
                field: Box::<str>::from(field),
            })
        }
        _ => Err(CompileError::UnknownStepField {
            step,
            field: Box::<str>::from(field),
        }),
    }
}

pub(super) fn validate_step_display_name(body: &Yaml<'_>, step: usize) -> Result<(), CompileError> {
    if body.as_str().is_some() {
        Ok(())
    } else {
        Err(CompileError::StepFieldShape {
            step,
            field: "name",
            expected: "a string",
        })
    }
}

pub(crate) fn validate_workflow_document_shape(doc: &Yaml<'_>) -> Result<(), CompileError> {
    validate_top_level_keys(doc)?;
    validate_workflow_version(doc)?;
    validate_workflow_trigger(doc)?;
    validate_optional_top_level_shapes(doc, true)?;
    validate_phase_zero_result(doc)?;
    let name = required_string_field(doc, "name")?;
    validate_public_name("name", name)?;
    let steps = required_sequence_field(doc, "steps")?;
    if steps.is_empty() {
        return Err(CompileError::EmptySteps);
    }
    validate_step_ids(steps)?;
    validate_phase_zero_step_shapes(steps)
}

pub(crate) fn validate_canonical_workflow_document_shape(
    doc: &Yaml<'_>,
) -> Result<(), CompileError> {
    validate_top_level_keys(doc)?;
    validate_workflow_version(doc)?;
    validate_workflow_trigger(doc)?;
    validate_optional_top_level_shapes(doc, false)?;
    let name = required_string_field(doc, "name")?;
    validate_public_name("name", name)?;
    let steps = required_sequence_field(doc, "steps")?;
    if steps.is_empty() {
        return Err(CompileError::EmptySteps);
    }
    validate_step_ids(steps)?;
    validate_canonical_phase_zero_step_shapes(steps, doc.as_mapping_get("result").is_some())
}

pub(super) fn validate_phase_zero_step_shapes(
    steps: &saphyr::Sequence<'_>,
) -> Result<(), CompileError> {
    let last_step = steps.len().checked_sub(1).ok_or(CompileError::EmptySteps)?;
    for (index, step) in steps.iter().enumerate() {
        validate_phase_zero_step_shape(step, index, last_step)?;
    }
    Ok(())
}

pub(super) fn validate_phase_zero_step_shape(
    step: &Yaml<'_>,
    index: usize,
    last_step: usize,
) -> Result<(), CompileError> {
    let StepSpec { primitive, body } = step_spec(step, index)?;
    match primitive {
        StepPrimitive::Run | StepPrimitive::Do => {
            validate_run_shape(body, index, last_step, primitive.as_str())
        }
        StepPrimitive::Set | StepPrimitive::Save => {
            validate_save_shape(body, index, last_step, primitive.as_str())
        }
        StepPrimitive::Choose => validate_choose_shape(body, index, last_step),
        StepPrimitive::ForEach => validate_for_each_shape(body, index, last_step),
        StepPrimitive::Parallel => validate_parallel_shape(body, index, last_step),
        StepPrimitive::Collect => validate_collect_shape(body, index, last_step),
        StepPrimitive::Aggregate => validate_aggregate_shape(body, index, last_step),
        StepPrimitive::Repeat => validate_repeat_shape(body, index, last_step),
        StepPrimitive::Wait => validate_wait_shape(body, index, last_step),
        StepPrimitive::Ask => validate_ask_shape(body, index, last_step),
        StepPrimitive::Finish => validate_finish_shape(body, index, last_step),
    }
}

pub(super) fn validate_canonical_phase_zero_step_shapes(
    steps: &saphyr::Sequence<'_>,
    has_result: bool,
) -> Result<(), CompileError> {
    let last_step = if has_result {
        steps.len()
    } else {
        steps.len().checked_sub(1).ok_or(CompileError::EmptySteps)?
    };
    for (index, step) in steps.iter().enumerate() {
        if has_result && steps_have_finish(std::slice::from_ref(step)) {
            return Err(CompileError::StepFieldShape {
                step: index,
                field: "finish",
                expected: "either finish or a top-level result mapping",
            });
        }
        validate_canonical_phase_zero_step_shape(step, index, last_step)?;
    }
    Ok(())
}

/// True when a `finish` step appears anywhere under `steps`, at any nesting depth. Bodies are
/// reached through `steps` and through the `steps` of each entry of `branches`.
fn steps_have_finish(steps: &[Yaml<'_>]) -> bool {
    let mut pending: Vec<&[Yaml<'_>]> = vec![steps];
    while let Some(list) = pending.pop() {
        for step in list {
            if step.as_mapping_get("finish").is_some() {
                return true;
            }
            pending.extend(nested_step_lists(step));
        }
    }
    false
}

fn nested_step_lists<'a>(step: &'a Yaml<'a>) -> Vec<&'a [Yaml<'a>]> {
    let mut lists = Vec::new();
    let Some(mapping) = step.as_mapping() else {
        return lists;
    };
    for (_, body) in mapping {
        if let Some(steps) = body.as_mapping_get("steps").and_then(|s| s.as_sequence()) {
            lists.push(steps.as_slice());
        }
        let branches = body
            .as_mapping_get("branches")
            .and_then(|b| b.as_sequence());
        for branch in branches.into_iter().flatten() {
            if let Some(steps) = branch.as_mapping_get("steps").and_then(|s| s.as_sequence()) {
                lists.push(steps.as_slice());
            }
        }
    }
    lists
}

pub(super) fn validate_canonical_phase_zero_step_shape(
    step: &Yaml<'_>,
    index: usize,
    last_step: usize,
) -> Result<(), CompileError> {
    let StepSpec { primitive, body } = canonical_step_spec(step, index)?;
    match primitive {
        StepPrimitive::Run | StepPrimitive::Do => {
            validate_run_shape(body, index, last_step, primitive.as_str())
        }
        StepPrimitive::Set | StepPrimitive::Save => {
            validate_save_shape(body, index, last_step, primitive.as_str())
        }
        StepPrimitive::Choose => validate_canonical_choose_shape(body, index, last_step),
        StepPrimitive::ForEach => validate_for_each_shape(body, index, last_step),
        StepPrimitive::Parallel => validate_together_shape(body, index, last_step),
        StepPrimitive::Collect => validate_collect_shape(body, index, last_step),
        StepPrimitive::Aggregate => validate_aggregate_shape(body, index, last_step),
        StepPrimitive::Repeat => validate_repeat_shape(body, index, last_step),
        StepPrimitive::Wait => validate_wait_shape(body, index, last_step),
        StepPrimitive::Ask => validate_ask_shape(body, index, last_step),
        StepPrimitive::Finish => validate_finish_shape(body, index, last_step),
    }
}

pub(super) fn validate_run_shape(
    body: &Yaml<'_>,
    index: usize,
    last_step: usize,
    primitive: &'static str,
) -> Result<(), CompileError> {
    reject_last_non_finish(index, last_step)?;
    if !body.is_mapping() {
        return Err(CompileError::UnsupportedStepPrimitive {
            step: index,
            primitive,
        });
    }
    reject_unknown_primitive_fields(body, index, primitive, &["action", "input", "with"])?;
    required_text_or_integer_field(body, index, "action", "a non-empty action id")?;
    if body.as_mapping_get("input").is_some() {
        required_text_or_integer_field(body, index, "input", "a non-empty slot index")?;
    }
    Ok(())
}

pub(super) fn validate_save_shape(
    body: &Yaml<'_>,
    index: usize,
    last_step: usize,
    primitive: &'static str,
) -> Result<(), CompileError> {
    reject_last_non_finish(index, last_step)?;
    if body.is_mapping() {
        Ok(())
    } else {
        Err(CompileError::StepFieldShape {
            step: index,
            field: primitive,
            expected: "an object",
        })
    }
}
