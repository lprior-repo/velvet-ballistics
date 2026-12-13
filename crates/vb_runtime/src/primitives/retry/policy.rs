#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DelayStrategy {
    None,
    Fixed,
    ExponentialBackoff,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    max_attempts: u16,
    delay_ms: u32,
    backoff_multiplier: u32,
    strategy: DelayStrategy,
}

impl RetryPolicy {
    pub fn new(
        max_attempts: u16,
        delay_ms: u32,
        backoff_multiplier: u32,
        strategy: DelayStrategy,
    ) -> Result<Self, RetryPolicyError> {
        if max_attempts == 0 {
            return Err(RetryPolicyError::ZeroMaxAttempts);
        }
        if backoff_multiplier == 0 {
            return Err(RetryPolicyError::ZeroBackoffMultiplier);
        }
        Ok(Self {
            max_attempts,
            delay_ms,
            backoff_multiplier,
            strategy,
        })
    }

    #[must_use]
    pub fn no_retry() -> Self {
        Self {
            max_attempts: 1,
            delay_ms: 0,
            backoff_multiplier: 1,
            strategy: DelayStrategy::None,
        }
    }

    #[must_use]
    pub fn default_policy() -> Self {
        Self {
            max_attempts: 3,
            delay_ms: 100,
            backoff_multiplier: 1,
            strategy: DelayStrategy::Fixed,
        }
    }

    #[must_use]
    pub const fn max_attempts(&self) -> u16 {
        self.max_attempts
    }

    #[must_use]
    pub const fn delay_ms(&self) -> u32 {
        self.delay_ms
    }

    #[must_use]
    pub const fn backoff_multiplier(&self) -> u32 {
        self.backoff_multiplier
    }

    #[must_use]
    pub const fn strategy(&self) -> DelayStrategy {
        self.strategy
    }
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self::default_policy()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RetryPolicyError {
    ZeroMaxAttempts,
    ZeroBackoffMultiplier,
    InvalidRetrySlotType {
        expected: &'static str,
        found: &'static str,
    },
    InvalidRetryState,
    NotRetriable,
}
