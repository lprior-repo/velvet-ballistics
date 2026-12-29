const CALLS: [&str; 1] = ["row_sequence::follows"];

#[path = "crates/vb_storage/src/recovery/complete_scalar/driver/events.rs"]
mod events {
impl Driver<'_> {
    pub(super) fn apply_bound_event(&mut self, event: &E) -> RecoveryResult<()> {
        self.refuse_unproven_checkpoint()?;
        match self.failure.take() {
            Some(failure) => self.apply_behind_failure(failure, event),
            None => self.apply_settled_event(event),
        }
    }

    pub(in crate::recovery::complete_scalar) fn apply_settled_event(
        &mut self,
        event: &E,
    ) -> RecoveryResult<()> {
        self.settle_outcome(event)?;
        self.apply_row(event)
    }

    pub(in crate::recovery::complete_scalar) fn apply_row(
        &mut self,
        event: &E,
    ) -> RecoveryResult<()> {
        self.validate_sequence(event)?;
        self.close_admission_prefix(event);
        self.dispatch_event(event)?;
        self.validate_step_budget()
    }

    pub(in crate::recovery::complete_scalar) fn validate_sequence(
        &mut self,
        event: &E,
    ) -> RecoveryResult<()> {
        let seq = event.seq().get();
        if !row_sequence::follows(event.run_id() == self.run_id, self.previous_seq, seq) {
            return Err(invalid(self.frame.pc(), "incomplete bound event sequence"));
        }
        self.previous_seq = Some(seq);
        Ok(())
    }

}
}
