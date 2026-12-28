const CALLS: [&str; 1] = ["value::covers_taint"];

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_003_chunks/chunk_001_preflight_completion.rs"]
mod chunk_001_preflight_completion {

fn reject_taint_downgrade(
    state: &RunState,
    input: SlotIdx,
    contract: &ActionContract,
    supplied: Taint,
) -> RuntimeResult<()> {
    let input_taint = state
        .frame
        .read_taint(input)
        .map_err(|_| RuntimeError::InvalidActionCompletion)?;
    validate_completion_taint(contract.idempotency, input_taint, supplied)
}

pub(crate) fn validate_completion_taint(
    idempotency: vb_core::action::Idempotency,
    input_taint: Taint,
    supplied: Taint,
) -> RuntimeResult<()> {
    let required = vb_core::action::propagate_action_taint(idempotency, input_taint);
    if covers_taint(required, supplied) {
        Ok(())
    } else {
        Err(RuntimeError::ActionTaintDowngrade { required, supplied })
    }
}
}
