const CALLS: [&str; 4] = ["ticket_match::permitted", "ticket_match::at", "ticket_match::valid_key", "ticket_match::same"];

#[path = "crates/vb_core/src/action/ticket.rs"]
mod ticket_pins {
impl ActionTicket {
    pub fn same_invocation(&self, other: &Self) -> bool {
        super::ticket_match::same(self.invocation(), other.invocation())
    }

    fn invocation(&self) -> super::ticket_match::Invocation {
        (
            self.run.get(),
            self.step.get(),
            self.seq.get(),
            self.action.get(),
            self.run_attempt,
            self.attempt,
            self.idempotency_key,
            self.capacity,
        )
    }

}
}

#[path = "crates/vb_core/src/action/ticket.rs"]
mod ticket_pins {
pub fn action_ticket_has_valid_key(ticket: ActionTicket) -> bool {
    let ActionTicket {
        run,
        step,
        seq,
        action,
        run_attempt,
        idempotency_key: key,
        ..
    } = ticket;
    super::ticket_match::valid_key(
        key,
        compute_step_action_key(run, run_attempt, step, seq, action),
        compute_action_idempotency_key(run, run_attempt, seq, action),
    )
}

}

#[path = "crates/vb_core/src/engine/step/action_lifecycle.rs"]
mod action_lifecycle_pins {
fn validate_suspended_ticket(
    ticket: ActionTicket,
    action: ActionId,
    step: StepIdx,
) -> Result<(), EngineError> {
    if !crate::action::ticket_match::at(ticket.action.get(), action.get()) {
        return Err(resume_rejection(
            ticket,
            ActionResumeRejection::ActionMismatch,
        ));
    }
    if !crate::action::ticket_match::at(ticket.step.get(), step.get()) {
        return Err(resume_rejection(
            ticket,
            ActionResumeRejection::StepNotCurrentPc,
        ));
    }
    validate_ticket_shape(ticket)
}

fn resolve_action_resume(
    plan: &CompiledWorkflow,
    run: &RunFrame,
    ticket: ActionTicket,
) -> Result<SuspendedActionContext, EngineError> {
    validate_resume_ticket(run, ticket)?;
    let node = plan
        .node(ticket.step)
        .ok_or(EngineError::InvalidProgramCounter { step: ticket.step })?;
    match &node.kind {
        CompiledNodeKind::Do { action, .. }
            if crate::action::ticket_match::at(action.get(), ticket.action.get()) =>
        {
            let output = node
                .output
                .slot()
                .ok_or(EngineError::MissingOutputSlot { step: ticket.step })?;
            Ok(SuspendedActionContext {
                step: ticket.step,
                output,
            })
        }
        CompiledNodeKind::Do { .. } => Err(resume_rejection(
            ticket,
            ActionResumeRejection::ActionMismatch,
        )),
        _ => Err(resume_rejection(ticket, ActionResumeRejection::NonDoNode)),
    }
}

}

#[path = "crates/vb_core/src/engine/step/action_lifecycle/validation.rs"]
mod validation_pins {
pub(super) fn validate_resume_ticket(
    run: &RunFrame,
    ticket: ActionTicket,
) -> Result<(), EngineError> {
    if ticket.run != run.run_id() {
        return Err(resume_rejection(ticket, ActionResumeRejection::RunMismatch));
    }
    if !crate::action::ticket_match::at(ticket.step.get(), run.pc().get()) {
        return Err(resume_rejection(
            ticket,
            ActionResumeRejection::StepNotCurrentPc,
        ));
    }
    validate_ticket_shape(ticket)?;
    if run.step_state(ticket.step)? != StepState::Running {
        return Err(resume_rejection(
            ticket,
            ActionResumeRejection::StepNotRunning,
        ));
    }
    Ok(())
}

pub(super) fn validate_ticket_shape(ticket: ActionTicket) -> Result<(), EngineError> {
    if ticket.attempt == 0 {
        return Err(resume_rejection(ticket, ActionResumeRejection::AttemptZero));
    }
    if ticket.capacity == 0 {
        return Err(resume_rejection(
            ticket,
            ActionResumeRejection::CapacityZero,
        ));
    }
    if !crate::action::ticket_match::permitted(ticket.attempt, ticket.capacity) {
        return Err(resume_rejection(
            ticket,
            ActionResumeRejection::AttemptExceedsCapacity,
        ));
    }
    if !action_ticket_has_valid_key(ticket) {
        return Err(resume_rejection(
            ticket,
            ActionResumeRejection::IdempotencyKeyMismatch,
        ));
    }
    Ok(())
}

}
