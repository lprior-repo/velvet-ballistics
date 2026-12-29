use super::SlotCompiler;
use crate::{CompileError, StepAst, StepPrimitive, WorkflowSource};
use std::collections::BTreeSet;

pub(super) fn record_numeric_inputs(
    source: &WorkflowSource,
    builder: &mut SlotCompiler,
) -> Result<(), CompileError> {
    let mut produced = BTreeSet::new();
    for (index, step) in source.steps().iter().enumerate() {
        let mut pending = vec![step];
        while let Some(step) = pending.pop() {
            visit(step, &produced, builder, &mut pending)?;
        }
        if matches!(
            step.primitive,
            StepPrimitive::Set { .. } | StepPrimitive::Do { .. }
        ) {
            let index = u16::try_from(index)
                .map_err(|_| CompileError::StepIndexOutOfRange { value: index })?;
            produced.insert(index);
        }
    }
    Ok(())
}

fn visit<'a>(
    step: &'a StepAst,
    produced: &BTreeSet<u16>,
    builder: &mut SlotCompiler,
    pending: &mut Vec<&'a StepAst>,
) -> Result<(), CompileError> {
    match &step.primitive {
        StepPrimitive::Do { input, .. } => record(input, produced, builder)?,
        StepPrimitive::ForEach { input, body, .. }
        | StepPrimitive::Aggregate { input, body, .. } => {
            record(input, produced, builder)?;
            pending.extend(body.iter().rev());
        }
        StepPrimitive::Collect { source, body, .. } => {
            record(source, produced, builder)?;
            pending.extend(body.iter().rev());
        }
        StepPrimitive::Repeat { body, .. } => pending.extend(body.iter().rev()),
        StepPrimitive::Choose { branches, .. } => {
            for branch in branches {
                record(&branch.when, produced, builder)?;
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
                record(text, produced, builder)?;
            }
        }
        StepPrimitive::Ask { prompt, timeout } => {
            record(prompt, produced, builder)?;
            if let Some(timeout) = timeout {
                record(timeout, produced, builder)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn record(
    text: &str,
    produced: &BTreeSet<u16>,
    builder: &mut SlotCompiler,
) -> Result<(), CompileError> {
    if text.starts_with('$') || text.parse::<i64>().is_err() {
        return Ok(());
    }
    let _ = produced;
    builder.materialize_numeric_literal(text)?;
    Ok(())
}
