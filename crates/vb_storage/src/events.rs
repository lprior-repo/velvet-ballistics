#![forbid(unsafe_code)]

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
#[path = "events/journal_projection_tests.rs"]
mod journal_projection_tests;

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
    fn ticket_events(run: RunId) -> [JournalEvent; 3] {
        let ticket = make_ticket(1, 1);
        let seq = EventSeq::new(2);
        let output = SlotIdx::new(1);
        let action_abi_digest = WorkflowDigest::from_bytes([1; 32]);
        [
            JournalEvent::ActionScheduledTicket {
                run,
                seq,
                ticket,
                input: SlotIdx::new(0),
                output,
                action_abi_digest,
            },
            JournalEvent::ActionCompletedEnvelope {
                run,
                seq,
                ticket,
                output,
                outcome: DurableActionOutcome::Ready,
                value: vec![],
                encoded_len: 0,
                taint: vb_core::Taint::Clean,
                value_digest: *blake3::hash(&[]).as_bytes(),
                action_abi_digest,
            },
            JournalEvent::ActionAbandoned { run, seq, ticket },
        ]
    }

    #[test]
    fn ticket_event_decode_requires_matching_run() -> crate::test_assertions::TestResult {
        use crate::constants::{MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES};
        for id in [7, 8] {
            for event in ticket_events(RunId::new(id)) {
                let bytes = crate::encode_record(
                    MAGIC_JOURNAL_EVENT,
                    event.record_kind(),
                    event.seq().get(),
                    &event,
                    MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
                )?;
                let result = crate::decode_record::<JournalEvent>(
                    &bytes,
                    MAGIC_JOURNAL_EVENT,
                    MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
                );
                if id == 7 {
                    check_assert_eq!(result?.1, event);
                } else {
                    check_condition!(matches!(result, Err(crate::JournalError::InvalidEvent)));
                    check_condition!(!event.is_valid());
                }
            }
        }
        Ok(())
    }
}
