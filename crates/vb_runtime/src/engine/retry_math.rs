#![forbid(unsafe_code)]

use crate::engine::jitter::jitter_delay;
use crate::engine::types::RetryPolicy;

#[path = "retry_math/cursor_iter.rs"]
mod cursor_iter;
pub use cursor_iter::RetryCursorIter;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicyLimits {
    pub max_attempts: u16,
    pub max_interval_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryCursor {
    pub attempt: u16,
    pub remaining: u16,
    pub delay_ms: u64,
    pub exhausted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RetryPolicyMathError {
    #[error("retry max_attempts must be nonzero")]
    ZeroMaxAttempts,
    #[error("retry max_attempts exceeded resource limit")]
    MaxAttemptsExceeded,
    #[error("retry base_delay_ms exceeded max interval")]
    BaseDelayExceeded,
    #[error("retry attempt must be one-based")]
    ZeroAttempt,
    #[error("retry attempt exceeded max_attempts")]
    AttemptExceeded,
    #[error("retry cursor delay exceeded max interval")]
    CursorDelayExceeded,
    #[error("retry cursor remaining exceeded max_attempts")]
    RemainingExceeded,
    #[error("retry cursor attempt/remaining window exceeds max_attempts")]
    InconsistentCursor,
}

impl RetryPolicy {
    pub const fn validate_against(
        self,
        limits: RetryPolicyLimits,
    ) -> Result<Self, RetryPolicyMathError> {
        if self.max_attempts == 0 {
            return Err(RetryPolicyMathError::ZeroMaxAttempts);
        }
        if self.max_attempts > limits.max_attempts {
            return Err(RetryPolicyMathError::MaxAttemptsExceeded);
        }
        if self.base_delay_ms > limits.max_interval_ms {
            return Err(RetryPolicyMathError::BaseDelayExceeded);
        }
        Ok(self)
    }

    pub fn delay_for_attempt(
        self,
        max_interval_ms: u64,
        attempt: u16,
    ) -> Result<u64, RetryPolicyMathError> {
        self.validate_attempt(attempt)?;
        Ok(self.delay_after_valid_attempt(max_interval_ms, attempt))
    }

    pub fn jittered_delay_for_attempt(
        self,
        max_interval_ms: u64,
        attempt: u16,
        rng: &mut impl rand::Rng,
    ) -> Result<u64, RetryPolicyMathError> {
        let delay = self.delay_for_attempt(max_interval_ms, attempt)?;
        Ok(jitter_delay(0, delay, rng))
    }

    pub fn jittered_next_cursor(
        self,
        max_interval_ms: u64,
        cursor: RetryCursor,
        rng: &mut impl rand::Rng,
    ) -> Result<RetryCursor, RetryPolicyMathError> {
        let next = self.next_cursor(max_interval_ms, cursor)?;
        if next.exhausted {
            return Ok(next);
        }
        Ok(RetryCursor {
            delay_ms: jitter_delay(0, next.delay_ms, rng),
            ..next
        })
    }

    pub fn cursors(self, max_interval_ms: u64) -> Result<RetryCursorIter, RetryPolicyMathError> {
        Ok(RetryCursorIter {
            policy: self,
            max_interval_ms,
            cursor: Some(self.initial_cursor()?),
        })
    }

    pub const fn initial_cursor(self) -> Result<RetryCursor, RetryPolicyMathError> {
        if self.max_attempts == 0 {
            return Err(RetryPolicyMathError::ZeroMaxAttempts);
        }
        Ok(RetryCursor {
            attempt: 1,
            remaining: self.max_attempts,
            delay_ms: 0,
            exhausted: false,
        })
    }

    pub fn next_cursor(
        self,
        max_interval_ms: u64,
        cursor: RetryCursor,
    ) -> Result<RetryCursor, RetryPolicyMathError> {
        self.validate_cursor(max_interval_ms, cursor)?;
        if cursor.exhausted || cursor.remaining <= 1 {
            return Ok(RetryCursor {
                remaining: 0,
                exhausted: true,
                ..cursor
            });
        }
        let next_attempt = cursor
            .attempt
            .checked_add(1)
            .ok_or(RetryPolicyMathError::InconsistentCursor)?;
        self.validate_attempt(next_attempt)?;
        Ok(RetryCursor {
            attempt: next_attempt,
            remaining: cursor.remaining.saturating_sub(1),
            delay_ms: self.delay_after_valid_attempt(max_interval_ms, cursor.attempt),
            exhausted: false,
        })
    }

    pub fn fast_forward_cursor(
        self,
        max_interval_ms: u64,
        cursor: RetryCursor,
        count: u16,
    ) -> Result<RetryCursor, RetryPolicyMathError> {
        self.validate_cursor(max_interval_ms, cursor)?;
        (0..count).try_fold(cursor, |current, _| {
            if current.exhausted {
                Ok(current)
            } else {
                self.next_cursor(max_interval_ms, current)
            }
        })
    }

    const fn validate_attempt(self, attempt: u16) -> Result<u16, RetryPolicyMathError> {
        if attempt == 0 {
            return Err(RetryPolicyMathError::ZeroAttempt);
        }
        if attempt > self.max_attempts {
            return Err(RetryPolicyMathError::AttemptExceeded);
        }
        Ok(attempt)
    }

    const fn validate_cursor(
        self,
        max_interval_ms: u64,
        cursor: RetryCursor,
    ) -> Result<RetryCursor, RetryPolicyMathError> {
        if cursor.delay_ms > max_interval_ms {
            return Err(RetryPolicyMathError::CursorDelayExceeded);
        }
        if cursor.remaining > self.max_attempts {
            return Err(RetryPolicyMathError::RemainingExceeded);
        }
        if cursor.exhausted {
            return Ok(cursor);
        }
        if cursor.remaining == 0 {
            return Err(RetryPolicyMathError::InconsistentCursor);
        }
        match cursor
            .attempt
            .checked_add(cursor.remaining.saturating_sub(1))
        {
            Some(last_attempt) if last_attempt <= self.max_attempts => {}
            _ => return Err(RetryPolicyMathError::InconsistentCursor),
        }
        match self.validate_attempt(cursor.attempt) {
            Ok(_) => Ok(cursor),
            Err(error) => Err(error),
        }
    }

    fn delay_after_valid_attempt(self, max_interval_ms: u64, attempt: u16) -> u64 {
        let clamped_base = self.base_delay_ms.min(max_interval_ms);
        if !self.exponential_backoff {
            return clamped_base;
        }
        (1..attempt).fold(clamped_base, |delay, _| {
            delay
                .checked_mul(2)
                .map_or(max_interval_ms, |next| next.min(max_interval_ms))
        })
    }
}

#[cfg(test)]
#[path = "retry_math/tests.rs"]
mod tests;
