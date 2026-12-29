const CALLS: [&str; 3] = ["recovery_scheduled_match::completion", "recovery_scheduled_match::failure", "resolution::resolved"];
#[path = "crates/vb_storage/src/recovery/types/replay.rs"]
mod replay {
impl ActionReplayTracker {
    pub(crate) fn require_scheduled_ticket(
        &self,
        ticket: ActionTicket,
        output: SlotIdx,
        action_abi_digest: WorkflowDigest,
    ) -> RecoveryResult<()> {
        let key = (ticket.action, ticket.step);
        let evidence = self.scheduled_tickets.get(&key).map(|held| {
            (
                held.ticket == ticket,
                held.output == output,
                held.action_abi_digest == action_abi_digest,
            )
        });
        match recovery_scheduled_match::completion(evidence) {
            Some(true) => Ok(()),
            Some(false) => Err(RecoveryError::ReplayDivergence {
                step: ticket.step,
                detail: String::from("action completion envelope does not match schedule ticket"),
            }),
            None => Err(RecoveryError::ReplayDivergence {
                step: ticket.step,
                detail: String::from("action completion envelope missing schedule ticket"),
            }),
        }
    }
    pub(crate) fn require_failed_attempt_matches_schedule(
        &self,
        action: ActionId,
        step: StepIdx,
        attempt: u16,
    ) -> RecoveryResult<()> {
        let scheduled = self
            .scheduled_tickets
            .get(&(action, step))
            .map(|row| row.ticket.attempt);
        if !recovery_scheduled_match::failure(scheduled, attempt) {
            return Err(RecoveryError::ReplayDivergence {
                step,
                detail: String::from("action failure attempt does not match schedule ticket"),
            });
        }
        Ok(())
    }
    pub fn is_resolved(&self, action: ActionId, step: StepIdx) -> bool {
        resolution::resolved(&self.completed, &self.failed, &(action, step))
    }
}
}
