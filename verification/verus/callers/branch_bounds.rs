const CALLS: [&str; 3] = ["branch_bounds::valid", "branch_bounds::has_previous", "branch_bounds::append_last"];

#[path = "crates/vb_runtime/src/primitives/together.rs"]
mod together_pins {
fn validate_together_targets(
    run: &RunFrame,
    branches: &[StepIdx],
    output: Option<SlotIdx>,
) -> Result<(SlotIdx, StepIdx), EngineError> {
    let iter_output = require_output(output, run.pc())?;
    if !super::branch_bounds::valid(iter_output.get(), run.slot_count()) {
        return Err(EngineError::SlotOutOfBounds { slot: iter_output });
    }
    let first_branch =
        branches
            .first()
            .copied()
            .ok_or(EngineError::InternalInvariantViolation {
                reason: "together branches checked nonzero".into(),
            })?;
    if !super::branch_bounds::valid(first_branch.get(), run.step_count()) {
        return Err(EngineError::InvalidProgramCounter { step: first_branch });
    }
    if run.executed() == u64::MAX {
        return Err(EngineError::StepCounterOverflow);
    }
    Ok((iter_output, first_branch))
}

pub fn together_branch(
    run: &mut RunFrame,
    store: &mut ValueStore,
    branch: impl Into<BranchIdx>,
    entry: StepIdx,
    _join: StepIdx,
    accumulator: SlotIdx,
    output: Option<SlotIdx>,
) -> Result<vb_core::EngineSignal, EngineError> {
    let branch = branch.into();
    if super::branch_bounds::has_previous(branch.get()) {
        let branch_output = require_output(output, run.pc())?;
        let previous_result = *run.read_slot(branch_output)?;
        expect_list(*run.read_slot(accumulator)?)?;
        preflight_slot_writes(run, &[accumulator], entry)?;
        append_to_accumulator(run, store, accumulator, previous_result, branch_output)?;
    }
    jump_to(run, entry)
}

}

#[path = "crates/vb_runtime/src/primitives/together/accumulator.rs"]
mod accumulator_pins {
pub(super) fn collect_join_result(
    run: &mut RunFrame,
    store: &mut ValueStore,
    accumulator: SlotIdx,
    output: SlotIdx,
) -> Result<(SlotValue, Taint), EngineError> {
    let acc_value = *run.read_slot(accumulator)?;
    let final_list = if super::super::branch_bounds::append_last(
        matches!(acc_value, SlotValue::List(_)),
        output.get(),
        accumulator.get(),
    ) {
        let last_result = *run.read_slot(output)?;
        append_to_accumulator(run, store, accumulator, last_result, output)?;
        *run.read_slot(accumulator)?
    } else {
        acc_value
    };
    let acc_taint = run.read_taint(accumulator)?;
    let out_taint = run.read_taint(output)?;
    Ok((final_list, join_taint(acc_taint, out_taint)))
}

}

#[path = "crates/vb_runtime/src/primitives/helpers/mod.rs"]
mod mod_pins {
pub(crate) fn require_next_step(
    run: &RunFrame,
    next: Option<StepIdx>,
    step: StepIdx,
) -> Result<StepIdx, EngineError> {
    let target = next.ok_or(EngineError::MissingNextStep { step })?;
    if !super::branch_bounds::valid(target.get(), run.step_count()) {
        return Err(EngineError::InvalidProgramCounter { step: target });
    }
    Ok(target)
}

}
