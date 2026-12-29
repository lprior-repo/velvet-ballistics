#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    pub max_attempts: u16,
    pub base_delay_ms: u64,
    pub exponential_backoff: bool,
}

impl RetryPolicy {
    pub const NEVER: Self = Self {
        max_attempts: vb_core::limits::NO_RETRY_ATTEMPTS,
        base_delay_ms: 0,
        exponential_backoff: false,
    };

    pub const DEFAULT: Self = Self {
        max_attempts: 3,
        base_delay_ms: 100,
        exponential_backoff: false,
    };
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RuntimeSignal {
    Continue,
    Finished(SlotValue),
    StepBudgetExhausted,
    AwaitingAction(ActionTicket),
    AwaitingWait,
    AwaitingAsk,
    UnknownEngineSignal {
        signal_debug: String,
    },
}
