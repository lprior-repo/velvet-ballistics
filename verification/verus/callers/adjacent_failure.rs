const CALLS: [&str; 1] = ["adjacent_failure::exact"];

#[path = "crates/vb_runtime/src/runtime/retry_recovery/validation/timer_checks.rs"]
mod timer_checks {
    pub(super) fn validate_failure_adjacency(
        failure: Option<FailureRow>,
        ticket: vb_core::ActionTicket,
    ) -> RuntimeResult<()> {
        let previous =
            failure.map(|row| (row.run.get(), row.step.get(), row.action.get(), row.attempt));
        let expected = (
            ticket.run.get(),
            ticket.step.get(),
            ticket.action.get(),
            ticket.attempt,
        );
        if !adjacent_failure::exact(previous, expected) {
            return Err(invalid("timer is not adjacent to the exact action failure"));
        }
        Ok(())
    }
}
