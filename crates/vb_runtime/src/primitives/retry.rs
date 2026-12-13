#![forbid(unsafe_code)]

use vb_core::action::{ActionFailure, RetrySafety};
use vb_core::errors::CoreError;
use vb_core::frame::RunFrame;
use vb_core::ids::SlotIdx;
use vb_core::value::SlotValue;

mod policy;

pub use self::policy::{DelayStrategy, RetryPolicy, RetryPolicyError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryState {
    current_attempt: u16,
    remaining: u16,
    current_delay_ms: u32,
}

impl RetryState {
    #[must_use]
    pub fn from_policy(policy: &RetryPolicy) -> Self {
        Self {
            current_attempt: 1,
            remaining: policy.max_attempts(),
            current_delay_ms: 0,
        }
    }

    #[must_use]
    pub const fn current_attempt(&self) -> u16 {
        self.current_attempt
    }

    #[must_use]
    pub const fn remaining(&self) -> u16 {
        self.remaining
    }

    #[must_use]
    pub const fn current_delay_ms(&self) -> u32 {
        self.current_delay_ms
    }

    #[must_use]
    pub const fn is_exhausted(&self) -> bool {
        self.remaining == 0
    }

    pub fn encode(&self) -> Result<i64, RetryPolicyError> {
        let delay_high = i64::from(self.current_delay_ms)
            .checked_shl(32)
            .ok_or(RetryPolicyError::InvalidRetryState)?;
        let attempt_mid = i64::from(self.current_attempt)
            .checked_shl(16)
            .ok_or(RetryPolicyError::InvalidRetryState)?;
        let remaining_low = i64::from(self.remaining);
        delay_high
            .checked_add(attempt_mid)
            .and_then(|v| v.checked_add(remaining_low))
            .ok_or(RetryPolicyError::InvalidRetryState)
    }

    pub fn decode(packed: i64) -> Result<Self, RetryPolicyError> {
        let current_delay_ms = u32::try_from((packed >> 32) & 0xFFFF_FFFF_i64)
            .map_err(|_| RetryPolicyError::InvalidRetryState)?;
        let current_attempt = u16::try_from((packed >> 16) & 0xFFFF_i64)
            .map_err(|_| RetryPolicyError::InvalidRetryState)?;
        let remaining =
            u16::try_from(packed & 0xFFFF_i64).map_err(|_| RetryPolicyError::InvalidRetryState)?;
        if current_attempt == 0 && remaining > 0 {
            return Err(RetryPolicyError::InvalidRetryState);
        }
        Ok(Self {
            current_attempt,
            remaining,
            current_delay_ms,
        })
    }

    pub fn write_to_slot(
        &self,
        frame: &mut RunFrame,
        slot: SlotIdx,
    ) -> Result<(), RetryPolicyError> {
        let packed = self.encode()?;
        frame
            .write_slot(slot, SlotValue::I64(packed))
            .map_err(|_| RetryPolicyError::InvalidRetryState)
    }

    pub fn read_from_slot(frame: &RunFrame, slot: SlotIdx) -> Result<Self, RetryPolicyError> {
        let value = frame
            .read_slot(slot)
            .map_err(|_| RetryPolicyError::InvalidRetryState)?;
        match *value {
            SlotValue::I64(packed) => Self::decode(packed),
            ref other => Err(RetryPolicyError::InvalidRetrySlotType {
                expected: "number",
                found: other.type_name(),
            }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RetryDecision {
    Retry { state: RetryState, delay_ms: u32 },
    Exhausted { max_attempts: u16 },
    NotRetriable,
}

pub fn is_failure_retriable(failure: &ActionFailure, retry_safety: RetrySafety) -> bool {
    match retry_safety {
        RetrySafety::Unsafe => false,
        RetrySafety::Safe | RetrySafety::KeyRequired => {
            failure.retry_policy == vb_core::action::RetryPolicy::Retryable
        }
        #[allow(unreachable_code)]
        _ => false,
    }
}

pub fn evaluate_retry(
    state: &RetryState,
    policy: &RetryPolicy,
    failure: &ActionFailure,
    retry_safety: RetrySafety,
) -> RetryDecision {
    if !is_failure_retriable(failure, retry_safety) {
        return RetryDecision::NotRetriable;
    }

    if state.remaining == 0 {
        return RetryDecision::Exhausted {
            max_attempts: policy.max_attempts(),
        };
    }

    let new_remaining = state.remaining.saturating_sub(1);
    let new_attempt = state.current_attempt.saturating_add(1);
    let delay_ms = compute_delay(policy, state.current_attempt);

    let new_state = RetryState {
        current_attempt: new_attempt,
        remaining: new_remaining,
        current_delay_ms: delay_ms,
    };

    RetryDecision::Retry {
        state: new_state,
        delay_ms,
    }
}

pub fn compute_delay(policy: &RetryPolicy, current_attempt: u16) -> u32 {
    match policy.strategy() {
        DelayStrategy::None => 0,
        DelayStrategy::Fixed => policy.delay_ms(),
        DelayStrategy::ExponentialBackoff => {
            let exponent = if current_attempt > 0 {
                u32::from(current_attempt.saturating_sub(1))
            } else {
                0
            };
            let mut delay = policy.delay_ms();
            let multiplier = policy.backoff_multiplier();
            if delay == 0 || multiplier == 1 {
                return delay;
            }
            let mut i: u32 = 0;
            while i < exponent {
                delay = match delay.checked_mul(multiplier) {
                    Some(d) => d,
                    None => {
                        return u32::MAX;
                    }
                };
                i = i.saturating_add(1);
            }
            delay
        }
    }
}

pub fn exhaustion_error(max_attempts: u16) -> CoreError {
    CoreError::RepeatExhausted { max: max_attempts }
}

pub fn retry_start(
    run: &mut RunFrame,
    policy: &RetryPolicy,
    slot: SlotIdx,
) -> Result<(), RetryPolicyError> {
    let state = RetryState::from_policy(policy);
    state.write_to_slot(run, slot)
}

pub fn retry_on_failure(
    run: &mut RunFrame,
    slot: SlotIdx,
    policy: &RetryPolicy,
    failure: &ActionFailure,
    retry_safety: RetrySafety,
) -> Result<RetryDecision, RetryPolicyError> {
    let state = RetryState::read_from_slot(run, slot)?;
    let decision = evaluate_retry(&state, policy, failure, retry_safety);
    if let RetryDecision::Retry { ref state, .. } = decision {
        state.write_to_slot(run, slot)?;
    }
    Ok(decision)
}

#[cfg(test)]
#[path = "retry/tests.rs"]
mod tests;
