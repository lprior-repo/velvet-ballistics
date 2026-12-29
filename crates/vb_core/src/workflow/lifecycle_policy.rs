#![cfg_attr(verus_keep_ghost, verifier::verify)]
#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug, PartialEq, Eq))]
#[non_exhaustive]
pub enum LifecycleState {
    Pending,
    Active,
    WaitingAnswer,
    Cancelled,
    Completed,
    Failed,
}

#[derive(Clone, Copy)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug, PartialEq, Eq))]
#[non_exhaustive]
pub enum LifecycleCommand {
    Cancel,
    Resume,
    Retry,
    Answer,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match cmd {
        LifecycleCommand::Cancel => matches!(state, LifecycleState::Active | LifecycleState::WaitingAnswer),
        LifecycleCommand::Resume => matches!(state, LifecycleState::Active),
        LifecycleCommand::Answer => matches!(state, LifecycleState::WaitingAnswer),
        LifecycleCommand::Retry => matches!(state, LifecycleState::Failed),
    }),
))]
pub(super) const fn permits(state: LifecycleState, cmd: LifecycleCommand) -> bool {
    matches!(
        (state, cmd),
        (LifecycleState::Active, LifecycleCommand::Cancel)
            | (
                LifecycleState::WaitingAnswer,
                LifecycleCommand::Cancel | LifecycleCommand::Answer
            )
            | (LifecycleState::Failed, LifecycleCommand::Retry)
    )
}
