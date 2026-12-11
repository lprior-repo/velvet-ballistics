#![forbid(unsafe_code)]
//! Journal event types and record kind identifiers.
//!
//! `JournalEvent` and `DurableActionOutcome` live in `event.rs`; this
//! module hosts the impl block plus the wire-format re-exports. The
//! wire-format sub-modules (`wire*`) and their `decode_*` /
//! `is_schema_one_shared_envelope_compatible` re-exports are unchanged.

#[cfg(test)]
use vb_core::RunId;

mod event;
mod identity;
mod validity;
mod value;
mod wire;

pub use wire::classify_journal_envelope;
pub(crate) use wire::{
    decode_journal_event_payload_for_envelope, is_schema_one_shared_envelope_compatible,
};

pub use event::{DurableActionOutcome, JournalEvent};

#[cfg(test)]
mod validity_tests {
    use super::*;
    use crate::EventSeq;
    use vb_core::{ActionId, ActionTicket, SeqNo, SlotIdx, StepIdx, WorkflowDigest};

    fn make_ticket(run_attempt: u16, attempt: u16) -> ActionTicket {
        let run = RunId::new(7);
        let seq = SeqNo::new(1);
        let action = ActionId::new(0);
        ActionTicket {
            run,
            step: StepIdx::new(0),
            seq,
            action,
            run_attempt,
            attempt,
            idempotency_key: vb_core::action::compute_action_idempotency_key(
                run,
                run_attempt,
                seq,
                action,
            ),
            capacity: 2,
            fencing_token: 0,
        }
    }

    #[test]
    fn ticket_events_reject_zero_run_attempt_in_is_valid() {
        let valid_ticket = make_ticket(1, 1);
        let zero_run_attempt = make_ticket(0, 1);

        let valid_abandoned = JournalEvent::ActionAbandoned {
            run: RunId::new(7),
            seq: EventSeq::new(1),
            ticket: valid_ticket,
        };
        assert!(valid_abandoned.is_valid());

        let invalid_abandoned = JournalEvent::ActionAbandoned {
            run: RunId::new(7),
            seq: EventSeq::new(1),
            ticket: zero_run_attempt,
        };
        assert!(!invalid_abandoned.is_valid());

        let invalid_scheduled = JournalEvent::ActionScheduledTicket {
            run: RunId::new(7),
            seq: EventSeq::new(2),
            ticket: zero_run_attempt,
            input: SlotIdx::new(0),
            output: SlotIdx::new(1),
            action_abi_digest: WorkflowDigest::from_bytes([0u8; crate::constants::DIGEST_BYTES]),
        };
        assert!(!invalid_scheduled.is_valid());
    }
}
