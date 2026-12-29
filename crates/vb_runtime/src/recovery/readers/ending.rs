#![forbid(unsafe_code)]

use super::RowReader;
use serde::{Deserialize, Serialize};
use vb_storage::JournalEvent as E;

#[path = "ending_kernel.rs"]
mod ending_kernel;
use ending_kernel::{Ending, Row};

/// Which attempt of the run the newest rows belong to, and whether it is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RunEnding(Ending);

impl Default for RunEnding {
    fn default() -> Self {
        Self(ending_kernel::first())
    }
}

impl RunEnding {
    #[cfg(test)]
    #[allow(dead_code)]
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

/// The highest attempt of the run in which a step started.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct NewestStart(u16);

impl NewestStart {
    pub(crate) const fn is_behind(self, proven: std::num::NonZeroU16) -> bool {
        self.0 > proven.get()
    }
}

impl RowReader for NewestStart {
    fn push(&mut self, row: &E) {
        if let E::StepStarted { attempt, .. } = row {
            self.0 = self.0.max(*attempt);
        }
    }
}
