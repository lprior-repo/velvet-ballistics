use crate::shard::helpers::call_mode::{self, CallMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegisteredExecutionMode {
    Live,
    ReconcileOnly,
}

impl RegisteredExecutionMode {
    /// The mode of a recovered run, by whether a call waited at the restart.
    pub(crate) const fn after_restart(a_call_waits: bool) -> Self {
        Self::from_calls(call_mode::after_restart(a_call_waits))
    }

    /// The mode once the waiting call settled. The next call of the run is a
    /// new one, which no restart has seen.
    pub(crate) const fn after_settled(self, tried_again: bool) -> Self {
        Self::from_calls(call_mode::after_settled(self.calls(), tried_again))
    }

    pub(crate) const fn may_execute(self) -> bool {
        call_mode::may_make(self.calls())
    }

    const fn calls(self) -> CallMode {
        match self {
            Self::Live => CallMode::Make,
            Self::ReconcileOnly => CallMode::LookUp,
        }
    }

    const fn from_calls(mode: CallMode) -> Self {
        match mode {
            CallMode::Make => Self::Live,
            CallMode::LookUp => Self::ReconcileOnly,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunState {
    pub registered_execution: RegisteredExecutionMode,
    pub frame: RunFrame,
    pub run_attempt: NonZeroU16,
    pub workflow: CompiledWorkflow,
    pub store: ValueStore,
    pub action_attempts: Box<[u16]>,
    pub admission: Option<crate::admission::RunAdmission>,
    pub run_started_millis: Option<u64>,
    pub collect_states: CollectStates,
    pub journal_bytes_written: u64,
    pub action_contracts: Box<[ActionContract]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectSnapshot {
    pub run: RunId,
    pub correlation: u64,
    pub pc: StepIdx,
    pub executed: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum InspectResponse {
    Found(InspectSnapshot),
    NotFound { run: RunId, correlation: u64 },
}
