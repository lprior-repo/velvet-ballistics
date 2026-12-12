#![forbid(unsafe_code)]

use crate::CompileError;
use crate::expression::ParsedExpression;
use vb_core::{AccessorProgram, ConstValue, ExprOp, ExprProgram, SlotIdx, WorkflowError};

#[path = "expression_bytecode_slot_refs.rs"]
#[cfg(test)]
mod slot_refs;

#[path = "expression_bytecode_step_refs.rs"]
mod step_refs;

#[path = "expression_bytecode_lowering.rs"]
mod lowering;

#[cfg(test)]
fn compile_expr_to_bytecode(
    expression: &ParsedExpression,
    constants: &mut Vec<ConstValue>,
) -> Result<ExprProgram, CompileError> {
    compile_expr_to_bytecode_with_resolver(
        expression,
        constants,
        &mut slot_refs::RejectingReferenceResolver,
    )
}

#[cfg(test)]
fn compile_expr_to_bytecode_with_accessors(
    expression: &ParsedExpression,
    constants: &mut Vec<ConstValue>,
    accessors: &mut Vec<AccessorProgram>,
) -> Result<ExprProgram, CompileError> {
    compile_expr_to_bytecode_with_resolver(
        expression,
        constants,
        &mut slot_refs::SlotAccessorReferenceResolver { accessors },
    )
}

pub(crate) fn compile_expr_to_bytecode_with_step_slots(
    expression: &ParsedExpression,
    constants: &mut Vec<ConstValue>,
    accessors: &mut Vec<AccessorProgram>,
    step_slots: &[(Box<str>, SlotIdx)],
) -> Result<ExprProgram, CompileError> {
    compile_expr_to_bytecode_with_resolver(
        expression,
        constants,
        &mut step_refs::StepSlotReferenceResolver {
            step_slots,
            accessors,
        },
    )
}

pub(crate) fn compile_expr_to_bytecode_with_resolver(
    expression: &ParsedExpression,
    constants: &mut Vec<ConstValue>,
    resolver: &mut impl ExpressionReferenceResolver,
) -> Result<ExprProgram, CompileError> {
    let mut ops = Vec::new();
    lowering::lower_expr(expression, constants, &mut ops, resolver)?;
    ExprProgram::try_from_ops(ops.into_boxed_slice())
        .map_err(|error| CompileError::Workflow(WorkflowError::Expression(error)))
}

pub(crate) trait ExpressionReferenceResolver {
    fn resolve_text(&mut self, _text: &str) -> Result<vb_core::SymbolId, CompileError> {
        Err(CompileError::ExpressionLoweringUnsupported {
            feature: "text constants".into(),
        })
    }

    fn resolve_reference(&mut self, reference: &str) -> Result<ExprOp, CompileError>;
}

fn split_reference_tail(tail: &str) -> (&str, Option<&str>) {
    match tail.split_once('.') {
        Some((slot, path)) => (slot, Some(path)),
        None => (tail, None),
    }
}

#[cfg(test)]
#[path = "expression_bytecode_tests.rs"]
mod tests;
