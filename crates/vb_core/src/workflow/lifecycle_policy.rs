#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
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
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub enum LifecycleCommand {
    Cancel,
    Resume,
    Retry,
    Answer,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match cmd {
        LifecycleCommand::Cancel => matches!(state, LifecycleState::Active | LifecycleState::WaitingAnswer),
        LifecycleCommand::Resume | LifecycleCommand::Answer => matches!(state, LifecycleState::WaitingAnswer),
        LifecycleCommand::Retry => matches!(state, LifecycleState::Failed),
    }),
))]
pub(super) const fn permits(state: LifecycleState, cmd: LifecycleCommand) -> bool {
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
