#![forbid(unsafe_code)]

use proptest::{prelude::*, test_runner::TestCaseError};
use vb_core::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_storage::{
    EventSeq, JournalError, JournalEvent,
    constants::{
        CRC_OFFSET, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES, RECORD_HEADER_BYTES,
    },
    decode_record, encode_record,
    records::RecordKind,
};

proptest! {
    #[test]
    fn po_3t44_009_run_accepted_roundtrip(run_val in 1u64..=1000u64) {
        let run = RunId::new(run_val);
        let digest = WorkflowDigest::from_bytes([42u8; 32]);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::ZERO,
            workflow: digest,
        };
        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let decoded = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("decode should succeed: {err}")))?;
        prop_assert_eq!(decoded.1.run_id(), run);
    }

    #[test]
    fn po_3t44_010_step_started_roundtrip(run_val in 1u64..=100u64, step_val in 0u16..=10u16) {
        let run = RunId::new(run_val);
        let event = JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(step_val),
            attempt: 1,
        };
        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::StepStarted,
            1,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let decoded = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("decode should succeed: {err}")))?;
        prop_assert_eq!(decoded.1.run_id(), run);
    }

    #[test]
    fn po_3t44_011_slot_written_roundtrip(run_val in 1u64..=100u64) {
        let run = RunId::new(run_val);
        let event = JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(2),
            slot: SlotIdx::new(0),
            value: Some(vec![1u8, 2u8, 3u8]),
            extra: None,
            attempt: 1,
        };
        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::SlotWritten,
            2,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let decoded = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("decode should succeed: {err}")))?;
        prop_assert_eq!(decoded.1.run_id(), run);
    }

    #[test]
    fn po_3t44_012_action_scheduled_roundtrip(run_val in 1u64..=100u64) {
        let run = RunId::new(run_val);
        let event = JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(3),
            action: ActionId::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        };
        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::ActionScheduled,
            3,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let decoded = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("decode should succeed: {err}")))?;
        prop_assert_eq!(decoded.1.run_id(), run);
    }

    #[test]
    fn po_3t44_013_action_completed_roundtrip(run_val in 1u64..=100u64) {
        let run = RunId::new(run_val);
        let event = JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(4),
            action: ActionId::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        };
        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::ActionCompleted,
            4,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let decoded = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("decode should succeed: {err}")))?;
        prop_assert_eq!(decoded.1.run_id(), run);
    }

    #[test]
    fn po_3t44_014_action_failed_roundtrip(run_val in 1u64..=100u64) {
        let run = RunId::new(run_val);
        let event = JournalEvent::ActionFailedEvent {
            run,
            seq: EventSeq::new(5),
            action: ActionId::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        };
        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::ActionFailed,
            5,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let decoded = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("decode should succeed: {err}")))?;
        prop_assert_eq!(decoded.1.run_id(), run);
    }

    #[test]
    fn po_3t44_015_wait_scheduled_roundtrip(run_val in 1u64..=100u64) {
        let run = RunId::new(run_val);
        let event = JournalEvent::WaitScheduledEvent {
            run,
            seq: EventSeq::new(6),
            step: StepIdx::new(0),
            attempt: 1,
        };
        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::WaitScheduled,
            6,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let decoded = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("decode should succeed: {err}")))?;
        prop_assert_eq!(decoded.1.run_id(), run);
    }

    #[test]
    fn po_3t44_016_ask_scheduled_roundtrip(run_val in 1u64..=100u64) {
        let run = RunId::new(run_val);
        let event = JournalEvent::AskScheduledEvent {
            run,
            seq: EventSeq::new(7),
            step: StepIdx::new(0),
            attempt: 1,
        };
        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::AskScheduled,
            7,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let decoded = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("decode should succeed: {err}")))?;
        prop_assert_eq!(decoded.1.run_id(), run);
    }

    #[test]
    fn po_3t44_017_ask_answered_roundtrip(run_val in 1u64..=100u64) {
        let run = RunId::new(run_val);
        let event = JournalEvent::AskAnsweredEvent {
            run,
            seq: EventSeq::new(8),
            step: StepIdx::new(0),
            attempt: 1,
        };
        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::AskAnswered,
            8,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let decoded = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("decode should succeed: {err}")))?;
        prop_assert_eq!(decoded.1.run_id(), run);
    }

    #[test]
    fn po_3t44_018_retry_scheduled_roundtrip(run_val in 1u64..=100u64) {
        let run = RunId::new(run_val);
        let event = JournalEvent::RetryScheduledEvent {
            run,
            seq: EventSeq::new(9),
            step: StepIdx::new(0),
            attempt: 2,
        };
        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RetryScheduled,
            9,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let decoded = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("decode should succeed: {err}")))?;
        prop_assert_eq!(decoded.1.run_id(), run);
    }

    #[test]
    fn po_3t44_019_run_cancelled_roundtrip(run_val in 1u64..=100u64) {
        let run = RunId::new(run_val);
        let event = JournalEvent::RunCancelled {
            run,
            seq: EventSeq::new(10),
            attempt: 1,
            reason: None,
        };
        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunCancelled,
            10,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let decoded = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("decode should succeed: {err}")))?;
        prop_assert_eq!(decoded.1.run_id(), run);
    }

    #[test]
    fn po_3t44_020_run_finished_roundtrip(run_val in 1u64..=100u64) {
        let run = RunId::new(run_val);
        let event = JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(11),
            result: SlotIdx::ZERO,
            attempt: 1,
        };
        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunFinished,
            11,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let decoded = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("decode should succeed: {err}")))?;
        prop_assert_eq!(decoded.1.run_id(), run);
    }

    #[test]
    fn po_3t44_021_run_failed_roundtrip(run_val in 1u64..=100u64) {
        let run = RunId::new(run_val);
        let event = JournalEvent::RunFailedEvent {
            run,
            seq: EventSeq::new(12),
            attempt: 1,
        };
        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunFailed,
            12,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let decoded = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("decode should succeed: {err}")))?;
        prop_assert_eq!(decoded.1.run_id(), run);
    }

    #[test]
    fn po_3t44_022_step_succeeded_roundtrip(run_val in 1u64..=100u64) {
        let run = RunId::new(run_val);
        let event = JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(13),
            step: StepIdx::new(0),
            output: SlotIdx::ZERO,
        };
        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::StepSucceeded,
            13,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let decoded = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("decode should succeed: {err}")))?;
        prop_assert_eq!(decoded.1.run_id(), run);
    }

    #[test]
    fn po_3t44_023_wrong_magic_rejected_first(run_val in 1u64..=10u64) {
        let run = RunId::new(run_val);
        let digest = WorkflowDigest::from_bytes([42u8; 32]);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::ZERO,
            workflow: digest,
        };
        let mut encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let magic_bytes = encoded
            .get_mut(0..4)
            .ok_or_else(|| TestCaseError::fail("encoded record missing magic bytes"))?;
        for byte in magic_bytes {
            *byte ^= 0xFF;
        }
        let result = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        match result {
            Err(JournalError::BadMagic { found }) => {
                prop_assert_eq!(found, MAGIC_JOURNAL_EVENT ^ u32::MAX);
            }
            other => {
                return Err(TestCaseError::fail(format!(
                    "wrong magic must yield exact BadMagic variant, got {other:?}"
                )));
            }
        }
    }

    #[test]
    fn po_3t44_024_payload_digest_mismatch_is_exact(run_val in 1u64..=10u64) {
        let run = RunId::new(run_val);
        let digest = WorkflowDigest::from_bytes([42u8; 32]);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::ZERO,
            workflow: digest,
        };
        let mut encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let payload_byte = encoded
            .get_mut(RECORD_HEADER_BYTES)
            .ok_or_else(|| TestCaseError::fail("encoded record missing payload byte"))?;
        *payload_byte ^= 0x01;
        let result = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        match result {
            Err(JournalError::PayloadDigestMismatch) => {}
            other => {
                return Err(TestCaseError::fail(format!(
                    "payload corruption must yield exact PayloadDigestMismatch variant, got {other:?}"
                )));
            }
        }
    }

    #[test]
    fn po_3t44_024b_header_checksum_wins_when_header_and_payload_corrupt(run_val in 1u64..=10u64) {
        let run = RunId::new(run_val);
        let digest = WorkflowDigest::from_bytes([42u8; 32]);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::ZERO,
            workflow: digest,
        };
        let mut encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let checksum_byte = encoded
            .get_mut(CRC_OFFSET)
            .ok_or_else(|| TestCaseError::fail("encoded record missing checksum byte"))?;
        *checksum_byte ^= 0x01;
        let payload_byte = encoded
            .get_mut(RECORD_HEADER_BYTES)
            .ok_or_else(|| TestCaseError::fail("encoded record missing payload byte"))?;
        *payload_byte ^= 0x01;
        let result = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        match result {
            Err(JournalError::HeaderChecksumMismatch) => {}
            other => {
                return Err(TestCaseError::fail(format!(
                    "header checksum mismatch must win before payload digest, got {other:?}"
                )));
            }
        }
    }

    #[test]
    fn po_3t44_025_payload_too_large_rejected(run_val in 1u64..=10u64) {
        let run = RunId::new(run_val);
        let digest = WorkflowDigest::from_bytes([42u8; 32]);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::ZERO,
            workflow: digest,
        };
        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let expected_payload_len = encoded
            .len()
            .checked_sub(RECORD_HEADER_BYTES)
            .and_then(|len| u32::try_from(len).ok())
            .ok_or_else(|| TestCaseError::fail("encoded payload length did not fit u32"))?;
        let too_small_max = 8;
        let result = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            too_small_max,
        );
        match result {
            Err(JournalError::PayloadTooLarge { len, max }) => {
                prop_assert_eq!((len, max), (expected_payload_len, too_small_max));
            }
            other => {
                return Err(TestCaseError::fail(format!(
                    "oversized payload must yield exact PayloadTooLarge variant, got {other:?}"
                )));
            }
        }
    }

    #[test]
    fn po_3t44_026_all_record_kind_ids_valid(kind_id in prop_oneof![10u16..=29u16, 31u16..=35u16]) {
        let kind = match kind_id {
            10 => RecordKind::RunAccepted,
            11 => RecordKind::StepStarted,
            12 => RecordKind::SlotWritten,
            13 => RecordKind::ActionScheduled,
            14 => RecordKind::ActionCompleted,
            15 => RecordKind::ActionFailed,
            16 => RecordKind::WaitScheduled,
            17 => RecordKind::AskScheduled,
            18 => RecordKind::AskAnswered,
            19 => RecordKind::RetryScheduled,
            20 => RecordKind::StepFailed,
            21 => RecordKind::RunCancelled,
            22 => RecordKind::RunFinished,
            23 => RecordKind::RunFailed,
            24 => RecordKind::RunAdmission,
            25 => RecordKind::RunResumed,
            26 => RecordKind::RunRetried,
            27 => RecordKind::RunAnswered,
            28 => RecordKind::RunKilled,
            29 => RecordKind::AskTimedOut,
            31 => RecordKind::WaitResolved,
            32 => RecordKind::ActionAbandoned,
            33 => RecordKind::StepSucceeded,
            34 => RecordKind::ActionScheduledTicket,
            35 => RecordKind::ActionCompletedEnvelope,
            _ => return Ok(()),
        };
        prop_assert_eq!(kind.id(), kind_id);
    }

    #[test]
    fn po_3t44_027_small_payload_roundtrip(run_val in 1u64..=100u64, _payload_len in 0u32..=256u32) {
        let run = RunId::new(run_val);
        let digest = WorkflowDigest::from_bytes([42u8; 32]);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::ZERO,
            workflow: digest,
        };
        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let decoded = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("decode should succeed: {err}")))?;
        prop_assert_eq!(decoded.1, event);
    }

    #[test]
    fn po_3t44_028_truncated_data_rejected(run_val in 1u64..=10u64) {
        let run = RunId::new(run_val);
        let digest = WorkflowDigest::from_bytes([42u8; 32]);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::ZERO,
            workflow: digest,
        };
        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let truncated_len = encoded
            .len()
            .checked_div(2)
            .ok_or_else(|| TestCaseError::fail("division by zero"))?;
        let truncated = encoded
            .get(..truncated_len)
            .ok_or_else(|| TestCaseError::fail("encoded truncation slice missing"))?;
        let result = decode_record::<JournalEvent>(
            truncated,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        match result {
            Err(JournalError::UnexpectedEof) => {}
            other => {
                return Err(TestCaseError::fail(format!(
                    "truncated record must yield exact UnexpectedEof variant, got {other:?}"
                )));
            }
        }
    }

    #[test]
    fn po_3t44_029_header_checksum_mismatch(run_val in 1u64..=10u64) {
        let run = RunId::new(run_val);
        let digest = WorkflowDigest::from_bytes([42u8; 32]);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::ZERO,
            workflow: digest,
        };
        let mut encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let checksum_byte = encoded
            .get_mut(CRC_OFFSET)
            .ok_or_else(|| TestCaseError::fail("encoded record missing checksum byte"))?;
        *checksum_byte ^= 0x01;
        let result = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        match result {
            Err(JournalError::HeaderChecksumMismatch) => {}
            other => {
                return Err(TestCaseError::fail(format!(
                    "header checksum corruption must yield exact HeaderChecksumMismatch variant, got {other:?}"
                )));
            }
        }
    }

    #[test]
    fn po_3t44_030_valid_record_decodes(run_val in 1u64..=10u64) {
        let run = RunId::new(run_val);
        let digest = WorkflowDigest::from_bytes([42u8; 32]);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::ZERO,
            workflow: digest,
        };
        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|err| TestCaseError::fail(format!("encode should succeed: {err}")))?;
        let result = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        prop_assert!(result.is_ok(), "valid record should decode successfully");
    }
}
