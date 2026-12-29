const CALLS: [&str; 1] = ["pending_authority::permits"];

#[path = "crates/vb_runtime/src/recovery/full/pending/validate.rs"]
mod validate {
    pub(super) fn validate_pending_action_ticket_event(
        expected_run: RunId,
        entry: &RecoveredPendingAction,
        event: PendingActionTicketEvent,
        workflow: &CompiledWorkflow,
        expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
    ) -> RuntimeResult<()> {
        if !pending_authority::permits(
            expected_run.get(),
            event.run.get(),
            event.ticket.run.get(),
            event.ticket.run_attempt,
            vb_core::action::retry::valid_ticket(event.ticket.attempt, event.ticket.capacity),
        ) || event.ticket.step != entry.step
            || event.ticket.action != entry.action
            || !action_ticket_has_valid_key(event.ticket)
        {
            return Err(cannot_resume_error("pending_actions"));
        }
        validate_pending_action_slots(event.ticket, event.input, event.output, workflow)?;
        validate_pending_action_abi(
            event.ticket.action,
            event.action_abi_digest,
            expected_action_abi_digests,
        )
    }
}
