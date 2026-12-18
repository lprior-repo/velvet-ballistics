#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug, PartialEq, Eq))]
#[derive(Clone, Copy)]
#[non_exhaustive]
pub enum RuntimeState {
    Initial,
    Running,
    Resumable,
    Resuming,
    Failed,
}

impl RuntimeState {
    #[must_use]
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
        out == (*self == RuntimeState::Resumable),
    ))]
    pub fn is_resumable(&self) -> bool {
        matches!(self, Self::Resumable)
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug, PartialEq, Eq))]
#[derive(Clone, Copy)]
#[non_exhaustive]
pub enum RuntimeEvent {
    Submit,
    Resume,
    ResumeRollback,
    DriveContinue,
    DriveFinished,
    AwaitAction,
    AwaitTimer,
    Fail,
    TerminalRemove,
}

impl RuntimeEvent {
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
        out == super::target(self),
    ))]
    pub(crate) fn target(self) -> Option<RuntimeState> {
        match self {
            Self::Submit => Some(RuntimeState::Initial),
            Self::Resume => Some(RuntimeState::Resuming),
            Self::DriveContinue => Some(RuntimeState::Running),
            Self::ResumeRollback | Self::AwaitAction | Self::AwaitTimer => {
                Some(RuntimeState::Resumable)
            }
            Self::DriveFinished | Self::Fail | Self::TerminalRemove => None,
        }
    }

    #[must_use]
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
        out == (super::target(*self) == None::<RuntimeState>),
    ))]
    pub fn is_terminal(&self) -> bool {
        self.target().is_none()
    }

    #[must_use]
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
        out == (super::target(*self) == Some(RuntimeState::Resumable)),
    ))]
    pub fn is_resumable(&self) -> bool {
        matches!(self.target(), Some(RuntimeState::Resumable))
    }
}
