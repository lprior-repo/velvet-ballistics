#![no_main]
#![forbid(unsafe_code)]

mod retry;

use libfuzzer_sys::fuzz_target;
use vb_core::{ActionId, ActionTicket, StepIdx};
use vb_runtime::RuntimeError::{AttemptBeyondMax, InvalidActionCompletion, StaleAttempt};
use vb_runtime::shard::helpers::{record_scheduled_attempt, validate_action_completion};

fuzz_target!(|data: &[u8]| {
    retry::drive(data, |state, ticket, current| {
        let incoming = ticket.attempt;
        let expected = if !(1..=ticket.capacity).contains(&incoming) {
            Err(AttemptBeyondMax {
                attempt: incoming,
                max: ticket.capacity,
            })
        } else if ticket.step != StepIdx::ZERO || incoming > current {
            Err(InvalidActionCompletion)
        } else if incoming < current {
            Err(StaleAttempt { incoming, current })
        } else {
            Ok(())
        };
        assert_eq!(validate_action_completion(state, ticket), expected);
        if ticket.step != StepIdx::ZERO || !(1..=ticket.capacity).contains(&incoming) {
            return current;
        }
        record_scheduled_attempt(state, ticket);
        let latest = ActionTicket {
            attempt: current.max(incoming),
            capacity: u16::MAX,
            ..ticket
        };
        assert_eq!(validate_action_completion(state, latest), Ok(()));
        let foreign = ActionTicket {
            action: ActionId::new(1),
            ..latest
        };
        assert_eq!(
            validate_action_completion(state, foreign),
            Err(InvalidActionCompletion)
        );
        let old = ActionTicket {
            run_attempt: 0,
            ..latest
        };
        assert_eq!(
            validate_action_completion(state, old),
            Err(StaleAttempt {
                incoming: 0,
                current: 1
            })
        );
        latest.attempt
    });
});
