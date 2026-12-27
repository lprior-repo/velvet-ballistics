#![forbid(unsafe_code)]

use vb_core::action::ActionFailureCode;
use vb_core::ids::{RunId, SlotIdx, StepIdx};

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum TraceEvent {
    StepStarted {
        run: RunId,
        step: StepIdx,
    },
    StepEnded {
        run: RunId,
        step: StepIdx,
    },
    SlotWritten {
        run: RunId,
        slot: SlotIdx,
        value: Vec<u8>,
    },
    ActionScheduled {
        run: RunId,
        step: StepIdx,
    },
    ActionCompleted {
        run: RunId,
        step: StepIdx,
    },
    ActionFailed {
        run: RunId,
        step: StepIdx,
        code: ActionFailureCode,
    },
    AskAnswered {
        run: RunId,
        step: StepIdx,
        slot: SlotIdx,
    },
    RunSubmitted {
        run: RunId,
    },
    RunFinished {
        run: RunId,
    },
    RunFailed {
        run: RunId,
    },
    RunCancelled {
        run: RunId,
    },
    RunKilled {
        run: RunId,
    },
    /// A command for this run was accepted from a client and then dropped.
    CommandDropped {
        run: RunId,
    },
}

impl TraceEvent {
    #[must_use]
    pub const fn run_id(&self) -> RunId {
        match self {
            Self::StepStarted { run, .. }
            | Self::StepEnded { run, .. }
            | Self::SlotWritten { run, .. }
            | Self::ActionScheduled { run, .. }
            | Self::ActionCompleted { run, .. }
            | Self::ActionFailed { run, .. }
            | Self::AskAnswered { run, .. }
            | Self::RunSubmitted { run }
            | Self::RunFinished { run }
            | Self::RunFailed { run }
            | Self::RunCancelled { run }
            | Self::RunKilled { run }
            | Self::CommandDropped { run } => *run,
        }
    }

    #[must_use]
    pub fn is_terminal_for_run(&self, target: RunId) -> bool {
        match self {
            Self::RunFinished { run }
            | Self::RunFailed { run }
            | Self::RunCancelled { run }
            | Self::RunKilled { run } => *run == target,
            Self::StepStarted { .. }
            | Self::StepEnded { .. }
            | Self::SlotWritten { .. }
            | Self::ActionScheduled { .. }
            | Self::ActionCompleted { .. }
            | Self::ActionFailed { .. }
            | Self::AskAnswered { .. }
            | Self::RunSubmitted { .. }
            | Self::CommandDropped { .. } => false,
        }
    }
}
