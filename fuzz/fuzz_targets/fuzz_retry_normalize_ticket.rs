#![no_main]
#![forbid(unsafe_code)]

mod retry;

use libfuzzer_sys::fuzz_target;
use vb_core::{ActionTicket, StepIdx};
use vb_runtime::RuntimeError;
use vb_runtime::shard::helpers::{normalize_scheduled_ticket, record_scheduled_attempt};

fuzz_target!(|data: &[u8]| {
    retry::drive(data, |state, ticket, current| {
        let attempt = current.max(ticket.attempt).max(1);
        let expected = if ticket.step != StepIdx::ZERO {
            Err(RuntimeError::InvalidActionCompletion)
        } else if attempt > ticket.capacity {
            Err(RuntimeError::AttemptBeyondMax {
                attempt,
                max: ticket.capacity,
            })
        } else {
            Ok(ActionTicket { attempt, ..ticket })
        };
        let actual = normalize_scheduled_ticket(state, ticket);
        assert_eq!(actual, expected);
        if let Ok(scheduled) = actual {
            record_scheduled_attempt(state, scheduled);
            attempt
        } else {
            current
        }
    });
});
