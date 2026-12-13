pub type RuntimeEngineResult<T> = Result<T, RuntimeEngineError>;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum RuntimeEngineError {
    #[error("{0}")]
    Core(EngineError),
    #[error("{0}")]
    Action(ActionError),
    #[error("retry exhausted for action {action:?} after {attempts} attempts")]
    RetryExhausted {
        action: ActionId,
        attempts: u16,
    },
    #[error("taint violation at step {step:?}")]
    TaintViolation {
        step: StepIdx,
    },
    #[error("branch count {requested} exceeds maximum {max}")]
    BranchLimitExceeded {
        max: usize,
        requested: usize,
    },
    #[error("unknown engine signal: {signal_debug}")]
    UnknownEngineSignal {
        signal_debug: String,
    },
    #[error("evidence gaps recorded: count={count}, last_slot={last_slot:?}")]
    EvidenceGapsRecorded {
        count: u64,
        last_slot: Option<SlotIdx>,
    },
}

impl From<EngineError> for RuntimeEngineError {
    fn from(error: EngineError) -> Self {
        Self::Core(error)
    }
}

impl From<ActionError> for RuntimeEngineError {
    fn from(error: ActionError) -> Self {
        Self::Action(error)
    }
}

impl RuntimeEngineError {
    pub const RETRY_EXHAUSTED_RUNTIME_CODE: &str = "RETRY_EXHAUSTED";
    pub const BRANCH_LIMIT_EXCEEDED_RUNTIME_CODE: &str = "BRANCH_LIMIT_EXCEEDED";
    pub const UNKNOWN_ENGINE_SIGNAL_RUNTIME_CODE: &str = "UNKNOWN_ENGINE_SIGNAL";
    pub const EVIDENCE_GAPS_RECORDED_RUNTIME_CODE: &str = "EVIDENCE_GAPS_RECORDED";

    #[must_use]
    pub const fn runtime_code(&self) -> Option<&'static str> {
        match self {
            Self::Core(error) => error.runtime_code(),
            Self::Action(error) => error.runtime_code(),
            Self::RetryExhausted { .. } => Some(Self::RETRY_EXHAUSTED_RUNTIME_CODE),
            Self::TaintViolation { .. } => None,
            Self::BranchLimitExceeded { .. } => Some(Self::BRANCH_LIMIT_EXCEEDED_RUNTIME_CODE),
            Self::UnknownEngineSignal { .. } => Some(Self::UNKNOWN_ENGINE_SIGNAL_RUNTIME_CODE),
            Self::EvidenceGapsRecorded { .. } => Some(Self::EVIDENCE_GAPS_RECORDED_RUNTIME_CODE),
        }
    }
}
