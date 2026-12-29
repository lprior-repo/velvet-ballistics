#![forbid(unsafe_code)]

use super::CanonicalScope;
use super::canonical_references::resolve_slot_reference_scoped;
use super::part_11::slot_idx_for_step;
use crate::CompileError;
use crate::mod_compile_errors::CompileErrors;
use crate::mod_compile_lowering::SlotCompiler;
use crate::mod_compile_lowering::part_05::lower_do;
use vb_core::{ActionId, SlotIdx, StepIdx};

pub(super) fn lower_canonical_do(
    id: StepIdx,
    step_index: usize,
    action: &str,
    input_expr: &str,
    next: Option<StepIdx>,
    scope: CanonicalScope<'_>,
    builder: &mut SlotCompiler,
) -> Result<Option<SlotIdx>, CompileErrors> {
    let action_id = resolve_action_id(action, step_index)?;

    let input_slot = if input_expr.parse::<i64>().is_ok() {
        builder
            .numeric_literal_slot(input_expr, step_index, "do.input")
            .map_err(|e| CompileErrors(vec![e]))?
    } else {
        resolve_do_input(input_expr, scope)?
    };
    builder.record_slot(input_slot);

    let output_slot = Some(slot_idx_for_step(step_index).map_err(|e| CompileErrors(vec![e]))?);
    if let Some(slot) = output_slot {
        builder.record_slot(slot);
    }

    let node = lower_do(id, action_id, input_slot, output_slot, next, builder);
    builder.push_node(node);

    Ok(output_slot)
}

fn resolve_action_id(action: &str, step_index: usize) -> Result<ActionId, CompileErrors> {
    let numeric = action.parse::<u16>().map_err(|_e| {
        CompileErrors(vec![CompileError::StepFieldShape {
            step: step_index,
            field: "action",
            expected: "numeric action ID (u16)",
        }])
    })?;
    Ok(ActionId::new(numeric))
}

fn resolve_do_input(input_expr: &str, scope: CanonicalScope<'_>) -> Result<SlotIdx, CompileErrors> {
    resolve_slot_reference_scoped(input_expr, scope).map_err(|e| CompileErrors(vec![e]))
}
