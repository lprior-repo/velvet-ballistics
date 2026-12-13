#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    pub fn is_resumable(&self) -> bool {
        matches!(self, Self::Resumable)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    #[must_use]
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::Fail | Self::TerminalRemove | Self::DriveFinished
        )
    }

    #[must_use]
    pub fn is_resumable(&self) -> bool {
        matches!(
            self,
            Self::AwaitAction | Self::AwaitTimer | Self::ResumeRollback
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ResumeStatus {
    Resumed,
    AlreadyRunning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumeResult {
    pub run_id: RunId,
    pub status: ResumeStatus,
    pub timestamp: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ResumeError {
    RunIdNotFound {
        run_id: RunId,
    },
    NotResumable {
        run_id: RunId,
        current_state: RuntimeState,
    },
    IncompleteHydration {
        run_id: RunId,
    },
    GateOpen {
        run_id: RunId,
        gate: vb_core::manual_gate::GateId,
    },
    JournalAppendFailed,
    JournalAppendFailedWithSource {
        source: Box<crate::RuntimeError>,
    },
    StructuredOutputFailed,
}

impl ResumeError {
    #[cold]
    pub(crate) fn journal_append_failed_with_source(source: crate::RuntimeError) -> Self {
        Self::JournalAppendFailedWithSource {
            source: Box::new(source),
        }
    }

    #[must_use]
    pub fn source_runtime_error(&self) -> Option<crate::RuntimeError> {
        match self {
            Self::JournalAppendFailedWithSource { source } => Some(source.as_ref().clone()),
            _ => None,
        }
    }
}
