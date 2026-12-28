const CALLS: [&str; 3] = ["ending_kernel::first", "ending_kernel::after", "ending_kernel::is_over"];

#[path = "crates/vb_runtime/src/recovery/readers/ending.rs"]
mod ending {
impl Default for RunEnding {
    fn default() -> Self {
        Self(ending_kernel::first())
    }

}

impl RunEnding {
    pub(crate) const fn attempt(self) -> u16 {
        self.0.attempt
    }

    pub(crate) const fn is_over(self) -> bool {
        ending_kernel::is_over(self.0)
    }

}

impl RowReader for RunEnding {
    fn push(&mut self, row: &E) {
        self.0 = ending_kernel::after(self.0, ending_row(row));
    }

}

fn ending_row(row: &E) -> Row {
    match row {
        // The tries of an action and the attempt that a checkpoint would start are counted
        // on their own.
        E::RetryCheckpoint { .. }
        | E::ActionScheduled { .. }
        | E::ActionCompletedEvent { .. }
        | E::ActionFailedEvent { .. }
        | E::RetryScheduledEvent { .. } => Row::Carries(None),
        // Legacy journals could commit the Ask expiry without the RunFailed row.
        E::AskTimedOutEvent { attempt, .. } => Row::Expired(*attempt),
        row if vb_storage::recovery::is_terminal_event(row) => {
            Row::Ended(row.attempt().unwrap_or(1))
        }
        row => Row::Carries(row.attempt()),
    }
}

}

