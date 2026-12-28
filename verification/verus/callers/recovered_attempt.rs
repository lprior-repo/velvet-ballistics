const CALLS: [&str; 3] = ["attempt_kernel::first", "attempt_kernel::follow", "attempt_kernel::complete"];

#[path = "crates/vb_runtime/src/runtime/recovery_product/attempts.rs"]
mod attempts {
impl RunAttemptAuthority {
    pub(super) fn validate(events: &[JournalEvent]) -> RuntimeResult<()> {
        let mut at = attempt_kernel::first();
        for event in events {
            at = attempt_kernel::follow(at, attempt_row(event)).ok_or_else(attempt_mismatch)?;
        }
        attempt_kernel::complete(at)
            .then_some(())
            .ok_or_else(attempt_mismatch)
    }

}
}

#[path = "crates/vb_runtime/src/runtime/recovery_product/attempts.rs"]
mod attempts {
fn attempt_row(event: &JournalEvent) -> AttemptRow {
    match event {
        // The attempt of an action, not of its run.
        JournalEvent::ActionFailedEvent { .. } => AttemptRow::Carries(None),
        JournalEvent::RunFailedEvent { attempt, .. } => AttemptRow::Failed(*attempt),
        JournalEvent::RetryCheckpoint { attempt, .. } => AttemptRow::Granted(*attempt),
        JournalEvent::RunContinuation { carrier } => {
            AttemptRow::Runs(carrier.header().actual_attempt())
        }
        JournalEvent::StepStarted { attempt, .. } => AttemptRow::Runs(*attempt),
        _ => AttemptRow::Carries(event.attempt()),
    }
}

}
