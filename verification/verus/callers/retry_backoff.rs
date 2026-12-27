const CALLS: [&str; 3] = ["backoff::doubled", "backoff::tries", "backoff::next_try"];

#[path = "crates/vb_runtime/src/engine/retry_math.rs"]
mod retry_math {
impl RetryPolicy {
    pub fn next_cursor(
        self,
        max_interval_ms: u64,
        cursor: RetryCursor,
    ) -> Result<RetryCursor, RetryPolicyMathError> {
        self.validate_cursor(max_interval_ms, cursor)?;
        let next = backoff::next_try(cursor.attempt, cursor.remaining);
        let Some((attempt, remaining)) = next.filter(|_| !cursor.exhausted) else {
            return Ok(RetryCursor {
                remaining: 0,
                exhausted: true,
                ..cursor
            });
        };
        self.validate_attempt(attempt)?;
        Ok(RetryCursor {
            attempt,
            remaining,
            delay_ms: self.delay_after_valid_attempt(max_interval_ms, cursor.attempt),
            exhausted: false,
        })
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
        match backoff::tries(cursor.attempt, cursor.remaining, self.max_attempts) {
            Tries::Valid => Ok(cursor),
            Tries::TooManyLeft => Err(RetryPolicyMathError::RemainingExceeded),
            Tries::Inconsistent => Err(RetryPolicyMathError::InconsistentCursor),
            Tries::NoAttempt => Err(RetryPolicyMathError::ZeroAttempt),
        }
    }

    fn delay_after_valid_attempt(self, max_interval_ms: u64, attempt: u16) -> u64 {
        let clamped_base = self.base_delay_ms.min(max_interval_ms);
        if !self.exponential_backoff {
            return clamped_base;
        }
        (1..attempt).fold(clamped_base, |delay, _| {
            backoff::doubled(delay, max_interval_ms)
        })
    }

}
}
