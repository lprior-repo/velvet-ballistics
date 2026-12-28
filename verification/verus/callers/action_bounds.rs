const CALLS: [&str; 5] = ["action_bounds::payload", "action_bounds::declared", "action_bounds::addressable", "action_bounds::reported", "action_bounds::incrementable"];

#[path = "crates/vb_core/src/action/validation.rs"]
mod validation {
pub fn validate_action_outcome(
    contract: &ActionContract,
    outcome: &ActionOutcome,
) -> Result<(), ActionError> {
    match outcome {
        ActionOutcome::Ready(output_ready) => validate_ready_outcome(contract, output_ready),
        ActionOutcome::Suspended(_) => validate_suspended_outcome(),
        ActionOutcome::Failed(failure) => validate_failed_outcome(contract, failure.encoded_len),
    }
}

fn validate_ready_outcome(
    contract: &ActionContract,
    output_ready: &ActionOutputReady,
) -> Result<(), ActionError> {
    check_output_slot_declared(output_ready.output_slot, contract.output_slot_count)?;
    check_output_size_in_bounds(output_ready.encoded_len, contract.max_output_bytes)?;
    Ok(())
}

fn check_output_size_in_bounds(actual_bytes: u32, max_bytes: u32) -> Result<(), ActionError> {
    if !super::action_bounds::payload(actual_bytes, max_bytes) {
        return Err(ActionError::PayloadTooLarge {
            max_bytes,
            actual_bytes,
        });
    }
    Ok(())
}

fn check_output_slot_declared(slot: SlotIdx, max_slots: u16) -> Result<(), ActionError> {
    let slot_raw = slot.get();
    if !super::action_bounds::declared(max_slots) {
        return Err(ActionError::OutputSlotOutOfBounds {
            slot: slot_raw,
            max_slots,
        });
    }
    Ok(())
}

fn validate_failed_outcome(contract: &ActionContract, encoded_len: u32) -> Result<(), ActionError> {
    check_output_size_in_bounds(encoded_len, contract.max_output_bytes)?;
    Ok(())
}

}

#[path = "crates/vb_core/src/engine/step/action_lifecycle.rs"]
mod action_lifecycle {
fn validate_contract_output_slot(
    ticket: ActionTicket,
    contract: &ActionContract,
) -> Result<(), EngineError> {
    if !crate::action::action_bounds::declared(contract.output_slot_count) {
        return Err(resume_rejection(
            ticket,
            ActionResumeRejection::ContractOutputUndeclared,
        ));
    }
    Ok(())
}

fn resolve_completion_context(
    plan: &CompiledWorkflow,
    run: &RunFrame,
    ticket: ActionTicket,
    output_slot: SlotIdx,
) -> Result<ResolvedActionCompletion, EngineError> {
    let resume = resolve_action_resume(plan, run, ticket)?;
    if resume.output != output_slot {
        return Err(resume_rejection(
            ticket,
            ActionResumeRejection::OutputMismatch,
        ));
    }
    if !crate::action::action_bounds::addressable(output_slot.get(), run.slot_count()) {
        return Err(EngineError::SlotOutOfBounds { slot: output_slot });
    }
    let next = resolve_completion_next(plan, run, resume.step)?;
    Ok(ResolvedActionCompletion {
        step: resume.step,
        next,
    })
}

fn resolve_completion_next(
    plan: &CompiledWorkflow,
    run: &RunFrame,
    step: StepIdx,
) -> Result<StepIdx, EngineError> {
    let next = plan
        .node(step)
        .ok_or(EngineError::InvalidProgramCounter { step })?
        .routing
        .next
        .step()
        .ok_or(EngineError::MissingNextStep { step })?;
    validate_next_step(plan, run, next)?;
    validate_can_increment(run)?;
    Ok(next)
}

fn validate_next_step(
    plan: &CompiledWorkflow,
    run: &RunFrame,
    next: StepIdx,
) -> Result<(), EngineError> {
    if !crate::action::action_bounds::addressable(next.get(), run.step_count()) || plan.node(next).is_none() {
        return Err(EngineError::InvalidProgramCounter { step: next });
    }
    Ok(())
}

fn validate_can_increment(run: &RunFrame) -> Result<(), EngineError> {
    if !crate::action::action_bounds::incrementable(run.executed(), u64::MAX) {
        return Err(EngineError::StepCounterOverflow);
    }
    Ok(())
}

}

#[path = "crates/vb_core/src/engine/step/action_lifecycle/validation.rs"]
mod validation {
pub(super) fn validate_resume_payload(
    ticket: ActionTicket,
    reported_len: u32,
    encoded_payload: &[u8],
    contract: &ActionContract,
) -> Result<(), EngineError> {
    validate_payload_contract(ticket, contract)?;
    let actual_len = encoded_payload_len(ticket, encoded_payload)?;
    validate_reported_payload_len(ticket, actual_len, reported_len)?;
    validate_payload_limit(ticket, actual_len, contract.max_output_bytes)
}

fn validate_payload_contract(
    ticket: ActionTicket,
    contract: &ActionContract,
) -> Result<(), EngineError> {
    if contract.id != ticket.action {
        return Err(resume_rejection(
            ticket,
            ActionResumeRejection::ContractMismatch,
        ));
    }
    Ok(())
}

fn validate_reported_payload_len(
    ticket: ActionTicket,
    actual_len: u32,
    reported_len: u32,
) -> Result<(), EngineError> {
    if !crate::action::action_bounds::reported(actual_len, reported_len) {
        return Err(resume_rejection(
            ticket,
            ActionResumeRejection::EncodedPayloadLenMismatch,
        ));
    }
    Ok(())
}

fn validate_payload_limit(
    ticket: ActionTicket,
    actual_len: u32,
    max_output_bytes: u32,
) -> Result<(), EngineError> {
    if !crate::action::action_bounds::payload(actual_len, max_output_bytes) {
        return Err(resume_rejection(
            ticket,
            ActionResumeRejection::EncodedPayloadTooLarge,
        ));
    }
    Ok(())
}

}
