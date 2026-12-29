use super::SlotCompiler;
use crate::{CompileError, StepAst, StepPrimitive, WorkflowSource};

pub(super) fn record_numeric_inputs(
    source: &WorkflowSource,
    builder: &mut SlotCompiler,
) -> Result<(), CompileError> {
    // reserve_source_slots has already checked the total step bound.
    let mut pending: Vec<_> = source.steps().iter().rev().collect();
    while let Some(step) = pending.pop() {
        visit(step, builder, &mut pending)?;
    }
    Ok(())
}

fn visit<'a>(
    step: &'a StepAst,
    builder: &mut SlotCompiler,
    pending: &mut Vec<&'a StepAst>,
) -> Result<(), CompileError> {
    match &step.primitive {
        StepPrimitive::Do { input, .. } => record(input, builder)?,
        StepPrimitive::ForEach { input, body, .. }
        | StepPrimitive::Aggregate { input, body, .. } => {
            record(input, builder)?;
            pending.extend(body.iter().rev());
        }
        StepPrimitive::Collect { source, body, .. } => {
            record(source, builder)?;
            pending.extend(body.iter().rev());
        }
        StepPrimitive::Repeat { body, .. } => pending.extend(body.iter().rev()),
        StepPrimitive::Choose { branches, .. } => {
            for branch in branches {
                record(&branch.when, builder)?;
                pending.extend(branch.steps.iter().rev());
            }
        }
        StepPrimitive::Together { branches } => {
            for branch in branches {
                pending.extend(branch.steps.iter().rev());
            }
        }
        StepPrimitive::Wait { event, timeout } => {
            for text in [event, timeout].into_iter().flatten() {
                record(text, builder)?;
            }
        }
        StepPrimitive::Ask { prompt, timeout } => {
            record(prompt, builder)?;
            if let Some(timeout) = timeout {
                record(timeout, builder)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn record(text: &str, builder: &mut SlotCompiler) -> Result<(), CompileError> {
    builder.materialize_numeric_literal(text).map(|_| ())
}
