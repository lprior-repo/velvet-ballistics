use super::SlotCompiler;
use crate::{CompileError, StepAst, StepPrimitive, WorkflowSource};

const MAX_SOURCE_STEPS: usize = 65_535;

pub(super) fn reserve_source_slots(
    source: &WorkflowSource,
    builder: &mut SlotCompiler,
) -> Result<(), CompileError> {
    let mut count = builder.slot_count()?;
    let mut pending = Vec::new();
    push_steps(&mut pending, source.steps())?;
    // Only positional outputs reserve slots. Source numbers are values.
    for (index, step) in source.steps().iter().enumerate() {
        if matches!(
            step.primitive,
            StepPrimitive::Set { .. } | StepPrimitive::Do { .. }
        ) {
            let slot = u16::try_from(index)
                .map_err(|_| CompileError::SlotIndexOutOfRange { value: i64::MAX })?;
            reserve_index(&mut count, slot)?;
        }
    }
    for _ in 0..MAX_SOURCE_STEPS {
        let Some(step) = pending.pop() else {
            return builder.reserve_slots(count);
        };
        push_nested_steps(&step.primitive, &mut pending)?;
    }
    if pending.is_empty() {
        builder.reserve_slots(count)
    } else {
        Err(source_step_limit())
    }
}

fn push_nested_steps<'a>(
    primitive: &'a StepPrimitive,
    pending: &mut Vec<&'a StepAst>,
) -> Result<(), CompileError> {
    match primitive {
        StepPrimitive::ForEach { body, .. }
        | StepPrimitive::Aggregate { body, .. }
        | StepPrimitive::Collect { body, .. }
        | StepPrimitive::Repeat { body, .. } => push_steps(pending, body),
        StepPrimitive::Together { branches } => {
            for branch in branches {
                push_steps(pending, &branch.steps)?;
            }
            Ok(())
        }
        StepPrimitive::Choose { branches, .. } => {
            for branch in branches {
                push_steps(pending, &branch.steps)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn reserve_index(count: &mut u16, index: u16) -> Result<(), CompileError> {
    let required = index
        .checked_add(1)
        .ok_or(CompileError::SlotIndexOutOfRange {
            value: i64::from(index),
        })?;
    *count = (*count).max(required);
    Ok(())
}

fn push_steps<'a>(
    pending: &mut Vec<&'a StepAst>,
    steps: &'a [StepAst],
) -> Result<(), CompileError> {
    let count = pending
        .len()
        .checked_add(steps.len())
        .ok_or_else(source_step_limit)?;
    if count > MAX_SOURCE_STEPS {
        return Err(source_step_limit());
    }
    pending
        .try_reserve(steps.len())
        .map_err(|_| source_step_limit())?;
    pending.extend(steps.iter().rev());
    Ok(())
}

fn source_step_limit() -> CompileError {
    CompileError::NodeLimit {
        limit: u32::from(u16::MAX),
    }
}

#[cfg(test)]
#[path = "source_slot_reservation_tests.rs"]
mod tests;
