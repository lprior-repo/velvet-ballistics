use super::{
    CompiledWorkflow, CompleteScalarReplay, E, RecoveryResult, SlotIdx, SlotValue, Taint,
    TraceReplayInput, TraceReplayMode, completed, driver, eligible, ends_after_success, invalid,
};

/// Replay a completed scalar step using the admitted inputs for this run.
/// The caller checks the artifact and run identity before loading the roots.
/// Recheck the input digest and declared taints before executing the prefix.
pub fn replay_scalar_success_with_inputs(
    events: &[E],
    plan: &CompiledWorkflow,
    inputs: &[(SlotIdx, SlotValue, Taint)],
) -> RecoveryResult<Option<CompleteScalarReplay>> {
    if inputs.is_empty() || !ends_after_success(events) {
        return Ok(None);
    }
    let roots = checked_roots(plan, inputs)?;
    if !eligible(events, plan, &roots)? {
        return Ok(None);
    }
    let frame = driver::replay_with_inputs(
        events,
        plan,
        &TraceReplayInput {
            initial_inputs: inputs,
            store_checkpoint: None,
            mode: TraceReplayMode::Scalar,
        },
    )?;
    completed(events, plan, frame).map(Some)
}

fn checked_roots(
    plan: &CompiledWorkflow,
    inputs: &[(SlotIdx, SlotValue, Taint)],
) -> RecoveryResult<Vec<(SlotIdx, SlotValue)>> {
    if inputs.len() > plan.input_slots().len() {
        return Err(invalid(plan.entry(), "too many scalar inputs"));
    }
    let mut taints = vec![None; usize::from(plan.slot_count())];
    for input in plan.input_slots() {
        let entry = taints
            .get_mut(input.slot.as_usize())
            .ok_or_else(|| invalid(plan.entry(), "invalid declared input slot"))?;
        *entry = Some(if input.constraint.secretness.is_secret() {
            Taint::Secret
        } else {
            Taint::Clean
        });
    }
    let mut roots = Vec::with_capacity(inputs.len());
    for &(slot, value, taint) in inputs {
        if taints.get(slot.as_usize()) != Some(&Some(taint)) {
            return Err(invalid(plan.entry(), "scalar input taint mismatch"));
        }
        roots.push((slot, value));
    }
    let filled = crate::inputs::prepare_scalar_inputs(plan, &roots)
        .map_err(|error| invalid(plan.entry(), error.to_string()))?;
    if filled.len() != roots.len() {
        return Err(invalid(plan.entry(), "missing retained input default"));
    }
    Ok(roots)
}
