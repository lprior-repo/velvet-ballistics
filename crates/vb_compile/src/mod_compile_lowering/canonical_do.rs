#![forbid(unsafe_code)]

use super::part_11::slot_idx_for_step;
use crate::CompileError;
use crate::mod_compile_errors::CompileErrors;
use crate::mod_compile_lowering::SlotCompiler;
use crate::mod_compile_lowering::part_05::lower_do;
use vb_core::{ActionId, SlotIdx, StepIdx};

pub(super) fn lower_canonical_do(
    id: StepIdx,
    step_index: usize,
    action_id: ActionId,
    input_slot: SlotIdx,
    next: Option<StepIdx>,
    builder: &mut SlotCompiler,
) -> Result<Option<SlotIdx>, CompileErrors> {
    builder.record_slot(input_slot);

    let output_slot = Some(slot_idx_for_step(step_index).map_err(|e| CompileErrors(vec![e]))?);
    if let Some(slot) = output_slot {
        builder.record_slot(slot);
    }

    let node = lower_do(id, action_id, input_slot, output_slot, next, builder);
    builder.push_node(node);

    Ok(output_slot)
}

pub(super) fn resolve_action_id(
    action: &str,
    step_index: usize,
) -> Result<ActionId, CompileErrors> {
    let numeric = action.parse::<u16>().map_err(|_e| {
        CompileErrors(vec![CompileError::StepFieldShape {
            step: step_index,
            field: "action",
            expected: "numeric action ID (u16)",
        }])
    })?;
    Ok(ActionId::new(numeric))
}
