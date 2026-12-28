#![no_main]
#![forbid(unsafe_code)]

mod retry;

use libfuzzer_sys::fuzz_target;
use vb_core::StepIdx;
use vb_runtime::RuntimeError;
use vb_runtime::engine::RetryPolicy;
use vb_runtime::shard::helpers::record_retry_attempt;

fuzz_target!(|data: &[u8]| {
    retry::drive(data, |state, ticket, current| {
        let policy = RetryPolicy {
            max_attempts: ticket.capacity,
            base_delay_ms: 0,
            exponential_backoff: false,
        };
        let previous = current.max(ticket.attempt);
        let (decision, next) = if !(1..=ticket.capacity).contains(&ticket.attempt) {
            (
                Err(RuntimeError::AttemptBeyondMax {
                    attempt: ticket.attempt,
                    max: ticket.capacity,
                }),
                current,
            )
        } else if ticket.step != StepIdx::ZERO {
            (Err(RuntimeError::InvalidActionCompletion), current)
        } else if previous < ticket.capacity {
            (Ok(true), previous.saturating_add(1))
        } else {
            (Ok(false), previous)
        };
        assert_eq!(record_retry_attempt(state, ticket, policy), decision);
        next
    });
});
