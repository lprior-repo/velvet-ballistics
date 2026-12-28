use super::{
    CompiledWorkflow, CompleteScalarReplay, E, RecoveryResult, ReplayNeed, SlotIdx, SlotValue,
    Taint, TraceReplayInput, TraceReplayMode, completed, driver, ends_after_success, invalid,
    replay_need,
};

/// Replay a scalar history using the admitted inputs for this run.
/// The caller checks the artifact and run identity before loading the roots.
/// Recheck the input digest and declared taints before executing the prefix.
///
/// After a durable success only replay recovers the next step, so a refusal
/// is an error. At any other cut the summary path recovers the history, and
/// older journals carry rows replay refuses. Replay there only keeps the
/// executed count the engine charged before the crash; a refused history
/// stays on the summary path.
pub fn replay_scalar_success_with_inputs(
    events: &[E],
    plan: &CompiledWorkflow,
    inputs: &[(SlotIdx, SlotValue, Taint)],
) -> RecoveryResult<Option<CompleteScalarReplay>> {
    if inputs.is_empty() {
        return Ok(None);
    }
    let replayed = replay_with_roots(events, plan, inputs);
    if ends_after_success(events) {
        return replayed;
    }
    Ok(replayed.ok().flatten())
}

fn replay_with_roots(
    events: &[E],
    plan: &CompiledWorkflow,
    inputs: &[(SlotIdx, SlotValue, Taint)],
) -> RecoveryResult<Option<CompleteScalarReplay>> {
    let roots = checked_roots(plan, inputs)?;
    let need = replay_need(events, plan, &roots)?;
    if need == ReplayNeed::None {
        return Ok(None);
    }
    let input = TraceReplayInput {
        initial_inputs: inputs,
        store_checkpoint: None,
        rewind_points: &[],
        mode: TraceReplayMode::Scalar,
    };
    let replayed = driver::replay_with_inputs(events, plan, &input)
        .and_then(|frame| completed(events, plan, frame));
    if need == ReplayNeed::CountOnly {
        return Ok(replayed.ok());
    }
    replayed.map(Some)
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
