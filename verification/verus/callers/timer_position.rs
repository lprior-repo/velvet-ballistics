const CALLS: [&str; 1] = ["timer_position::bound"];

#[path = "crates/vb_runtime/src/runtime/retry_recovery/validation/timer_checks.rs"]
mod timer_checks {
    fn validate_checkpoint_ticket_fields(
        checkpoint: &RunCheckpointV1,
        run: RunId,
        schedule: (vb_storage::EventSeq, vb_core::StepIdx, u16),
        ticket: vb_core::ActionTicket,
        timer: &RetryTimerV1,
    ) -> RuntimeResult<()> {
        let (seq, step, attempt) = schedule;
        let image = (
            checkpoint.run_id.get(),
            checkpoint.retry_step.get(),
            checkpoint.run_attempt.get(),
        );
        if !timer_position::bound(
            image,
            (ticket.run.get(), ticket.step.get(), ticket.run_attempt),
            (run.get(), step.get(), attempt),
            checkpoint.prior_seq,
            seq.get(),
            checkpoint.action_attempts.get(step.as_usize()).copied(),
            timer.next_attempt,
        ) {
            return Err(invalid("checkpoint/failure/policy identity mismatch"));
        }
        Ok(())
    }
}
