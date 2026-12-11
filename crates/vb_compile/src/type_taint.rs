#![forbid(unsafe_code)]

use crate::ast::{AstMapEntry, AstValue, StepKindAst, WorkflowAst};
use crate::{CompileError, CompileErrors};

use vb_validate::type_taint::Taint;

#[path = "type_taint_expr.rs"]
mod expr;

use expr::{optional_object_fact, validate_condition, validate_public_result, value_fact};

pub(crate) fn validate_workflow_ast(ast: &WorkflowAst) -> Result<(), CompileErrors> {
    let mut facts = Facts::new(ast);
    validate_steps(ast, &mut facts)
}

#[cfg(test)]
pub(crate) fn slot_taints_for_test(ast: &WorkflowAst) -> Result<Vec<Option<Taint>>, CompileErrors> {
    let mut facts = Facts::new(ast);
    validate_steps(ast, &mut facts)?;
    Ok(facts
        .slots
        .into_iter()
        .map(|slot| slot.map(|fact| fact.taint))
        .collect())
}

mod facts;
use facts::{Facts, ValueFact, ValueType};

fn validate_steps(ast: &WorkflowAst, facts: &mut Facts<'_>) -> Result<(), CompileErrors> {
    let mut errors = Vec::new();
    for (index, step) in ast.steps.iter().enumerate() {
        match &step.kind {
            StepKindAst::Run { input, .. } => {
                let taint = match facts.read_slot(input.as_usize(), "run.input") {
                    Ok(fact) => fact.taint,
                    Err(e) => {
                        errors.push(e);
                        Taint::Clean
                    }
                };
                facts.write_slot(
                    index,
                    ValueFact {
                        value_type: ValueType::Any,
                        taint,
                    },
                );
            }
            StepKindAst::Save { fields } => facts.write_slot(index, save_fact(fields, facts)),
            StepKindAst::Choose { condition, .. } => {
                if let Err(e) = validate_condition(condition, facts) {
                    errors.push(e);
                }
            }
            StepKindAst::ForEach { input, item, .. } => {
                let taint = match facts.read_slot(input.as_usize(), "for_each.input") {
                    Ok(fact) => fact.taint,
                    Err(e) => {
                        errors.push(e);
                        Taint::Clean
                    }
                };
                let propagated = ValueFact {
                    value_type: ValueType::Any,
                    taint,
                };
                facts.write_slot(item.as_usize(), propagated);
                facts.write_slot(index, propagated);
            }
            StepKindAst::Together { .. } => {
                facts.write_slot(index, ValueFact::clean(ValueType::Any));
            }
            StepKindAst::Collect { source, .. } => {
                let taint = match facts.read_slot(source.as_usize(), "collect.source") {
                    Ok(fact) => fact.taint,
                    Err(e) => {
                        errors.push(e);
                        Taint::Clean
                    }
                };
                facts.write_slot(
                    index,
                    ValueFact {
                        value_type: ValueType::Any,
                        taint,
                    },
                );
            }
            StepKindAst::Reduce {
                input,
                accumulator,
                initial,
            } => {
                let input_taint = match facts.read_slot(input.as_usize(), "reduce.input") {
                    Ok(fact) => fact.taint,
                    Err(e) => {
                        errors.push(e);
                        Taint::Clean
                    }
                };
                let initial_taint = value_fact(initial, Some(facts)).taint;
                let propagated = ValueFact {
                    value_type: ValueType::Any,
                    taint: input_taint.merge(initial_taint),
                };
                facts.write_slot(accumulator.as_usize(), propagated);
                facts.write_slot(index, propagated);
            }
            StepKindAst::Repeat { .. } => {
                if let Some(attempt_slot) = index.checked_add(1) {
                    facts.write_slot(attempt_slot, ValueFact::clean(ValueType::Any));
                } else {
                    errors.push(CompileError::SlotIndexOutOfRange { value: i64::MAX });
                }
                facts.write_slot(index, ValueFact::clean(ValueType::Any));
            }
            StepKindAst::Wait { .. } => facts.write_slot(index, ValueFact::clean(ValueType::Any)),
            StepKindAst::Ask { answer, .. } => {
                facts.write_slot(answer.as_usize(), ValueFact::clean(ValueType::Any));
                facts.write_slot(index, ValueFact::clean(ValueType::Any));
            }
            StepKindAst::Finish { result } => {
                if let Err(e) = validate_public_result(result, facts) {
                    errors.push(e);
                }
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(CompileErrors(errors))
    }
}

fn save_fact(fields: &[AstMapEntry<AstValue>], facts: &Facts<'_>) -> ValueFact {
    match single_value_field(fields) {
        Some(value) => value_fact(value, Some(facts)),
        None => optional_object_fact(fields, Some(facts)),
    }
}

fn single_value_field(fields: &[AstMapEntry<AstValue>]) -> Option<&AstValue> {
    match fields {
        [entry] if entry.name.as_ref() == "value" => Some(&entry.value),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
