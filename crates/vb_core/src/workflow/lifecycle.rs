#![forbid(unsafe_code)]

use crate::ids::RunId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum LifecycleState {
    Pending,
    Active,
    WaitingAnswer,
    Cancelled,
    Completed,
    Failed,
}

impl LifecycleState {
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Cancelled | Self::Completed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum LifecycleCommand {
    Cancel,
    Resume,
    Retry,
    Answer,
}

#[must_use]
pub const fn check_lifecycle_transition(state: LifecycleState, cmd: LifecycleCommand) -> bool {
    matches!(
        (state, cmd),
        (LifecycleState::Active, LifecycleCommand::Cancel)
            | (
                LifecycleState::WaitingAnswer,
                LifecycleCommand::Cancel | LifecycleCommand::Resume | LifecycleCommand::Answer
            )
            | (LifecycleState::Failed, LifecycleCommand::Retry)
    )
}

#[derive(Debug, Clone)]
pub struct RunState {
    pub lifecycle: LifecycleState,
    pub run_id: RunId,
}

impl RunState {
    #[must_use]
    pub const fn is_terminal(&self) -> bool {
        self.lifecycle.is_terminal()
    }
}
