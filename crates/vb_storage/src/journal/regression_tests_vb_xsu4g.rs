#![forbid(unsafe_code)]

use crate::{
    DurableActionOutcome, EventSeq, JournalEvent,
    codec::encode_record,
    constants::{MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES},
    journal::parse_event,
};
use vb_core::{
    ActionId, ActionTicket, RunId, SlotIdx, StepIdx, WorkflowDigest, ids::SeqNo, value::Taint,
};

fn sample_completed_envelope() -> JournalEvent {
    JournalEvent::ActionCompletedEnvelope {
        run: RunId::new(0x0123_4567_89AB_CDEF_u64),
        seq: EventSeq::new(1),
        ticket: ActionTicket {
            run: RunId::new(0x0123_4567_89AB_CDEF_u64),
            step: StepIdx::new(0x00C3),
            seq: SeqNo::new(0x0042_1337_9000_0001_u64),
            action: ActionId::new(0x07B7),
            run_attempt: 1,
            attempt: 2,
            idempotency_key: 0xA5A5_A5A5_5A5A_5A5A_B0B0_B0B0_0B0B_0B0B_u128,
            capacity: 5,
            fencing_token: 0,
        },
        output: SlotIdx::new(3),
        outcome: DurableActionOutcome::Ready,
        value: vec![0xDE, 0xAD, 0xBE, 0xEF],
        encoded_len: 4,
        taint: Taint::Clean,
        value_digest: [0x5A; 32],
        action_abi_digest: WorkflowDigest::from_bytes([0xC0; 32]),
    }
}

#[test]
fn action_completed_envelope_roundtrips_through_parse_event() -> crate::test_assertions::TestResult
{
    let original = sample_completed_envelope();

    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        original.record_kind(),
        original.seq().get(),
        &original,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;

    let parsed = parse_event(&bytes)?;

    match parsed {
        JournalEvent::ActionCompletedEnvelope {
            run,
            seq,
            ticket,
            output,
            outcome,
            value,
            encoded_len,
            taint,
            value_digest,
            action_abi_digest,
        } => {
            check_assert_eq!(
                run,
                RunId::new(0x0123_4567_89AB_CDEF_u64),
                "run must survive"
            );
            check_assert_eq!(seq, EventSeq::new(1), "seq must survive");

            let expected_ticket = ActionTicket {
                run: RunId::new(0x0123_4567_89AB_CDEF_u64),
                step: StepIdx::new(0x00C3),
                seq: SeqNo::new(0x0042_1337_9000_0001_u64),
                action: ActionId::new(0x07B7),
                run_attempt: 1,
                attempt: 2,
                idempotency_key: 0xA5A5_A5A5_5A5A_5A5A_B0B0_B0B0_0B0B_0B0B_u128,
                capacity: 5,
                fencing_token: 0,
            };
            check_assert_eq!(
                ticket,
                expected_ticket,
                "ActionTicket must survive journal encode/decode verbatim"
            );
            check_assert_eq!(
                ticket.idempotency_key,
                expected_ticket.idempotency_key,
                "ActionCompletedEnvelope.ticket.idempotency_key must survive roundtrip"
            );

            check_assert_eq!(output, SlotIdx::new(3), "output slot must survive");
            check_assert_eq!(outcome, DurableActionOutcome::Ready, "outcome must survive");
            check_assert_eq!(
                value,
                vec![0xDE, 0xAD, 0xBE, 0xEF],
                "value bytes must survive"
            );
            check_assert_eq!(encoded_len, 4, "encoded_len must survive");
            check_assert_eq!(taint, Taint::Clean, "taint must survive");
            check_assert_eq!(value_digest, [0x5A; 32], "value_digest must survive");
            check_assert_eq!(
                action_abi_digest,
                WorkflowDigest::from_bytes([0xC0; 32]),
                "action_abi_digest must survive"
            );
        }
        other => return Err(format!("expected ActionCompletedEnvelope, got {other:?}").into()),
    }
    Ok(())
}

fn temp_journal() -> crate::test_assertions::TestResult<(tempfile::TempDir, crate::FjallJournal)> {
    let temp = tempfile::tempdir()?;
    let journal = crate::FjallJournal::open(temp.path(), None)?;
    Ok((temp, journal))
}

#[test]
fn action_completed_envelope_roundtrips_through_fjall_journal() -> crate::test_assertions::TestResult
{
    let (temp, journal) = temp_journal()?;
    let original = sample_completed_envelope();

    let run_accepted = JournalEvent::RunAccepted {
        run: original.run_id(),
        seq: EventSeq::new(0),
        workflow: WorkflowDigest::from_bytes([0xAA; 32]),
    };
    let batch = [run_accepted, original.clone()];
    journal.append_strict_batch(&batch)?;

    let replayed = journal.events_for_run(original.run_id())?;

    check_assert_eq!(replayed.len(), 2, "replay must yield both seeded events");
    let replayed_envelope = replayed
        .iter()
        .find(|event| matches!(event, JournalEvent::ActionCompletedEnvelope { .. }))
        .ok_or("replayed stream must contain the ActionCompletedEnvelope")?;
    check_assert_eq!(
        replayed_envelope,
        &original,
        "replayed ActionCompletedEnvelope must equal original including full ticket"
    );

    match replayed_envelope {
        JournalEvent::ActionCompletedEnvelope { ticket, .. } => {
            check_assert_eq!(
                ticket.idempotency_key,
                0xA5A5_A5A5_5A5A_5A5A_B0B0_B0B0_0B0B_0B0B_u128,
                "replayed envelope's ticket.idempotency_key must equal the original"
            );
            check_assert_eq!(
                ticket.run,
                RunId::new(0x0123_4567_89AB_CDEF_u64),
                "replayed envelope's ticket.run must equal the original"
            );
            check_assert_eq!(
                ticket.seq,
                SeqNo::new(0x0042_1337_9000_0001_u64),
                "replayed envelope's ticket.seq must equal the original"
            );
            check_assert_eq!(
                ticket.action,
                ActionId::new(0x07B7),
                "ticket.action must survive"
            );
            check_assert_eq!(
                ticket.step,
                StepIdx::new(0x00C3),
                "ticket.step must survive"
            );
            check_assert_eq!(ticket.attempt, 2, "ticket.attempt must survive");
            check_assert_eq!(ticket.capacity, 5, "ticket.capacity must survive");
        }
        other => return Err(format!("expected ActionCompletedEnvelope, got {other:?}").into()),
    }

    drop(temp);
    Ok(())
}
