use proptest::prelude::*;
use vb_storage::MAGIC_JOURNAL_EVENT;

proptest! {
    #[test]
    fn proptest_journal_event_roundtrip(
        seq in 0u64..1000u64,
    ) {
        let max_payload_len = 1024u32;

        let event = vb_storage::JournalEvent::RunAccepted {
            run: vb_core::RunId::new(42),
            seq: vb_storage::EventSeq::new(seq),
            workflow: vb_core::WorkflowDigest::from_bytes([0xAB; 32]),
        };

        let encoded = vb_storage::encode_record(
            MAGIC_JOURNAL_EVENT,
            event.record_kind(),
            event.seq().get(),
            &event,
            max_payload_len,
        ).map_err(|error| TestCaseError::fail(format!(
            "encode must succeed for valid event: {error:?}"
        )))?;

        let decoded = vb_storage::decode_record::<vb_storage::JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            max_payload_len,
        ).map_err(|error| TestCaseError::fail(format!(
            "roundtrip decode must succeed: {error:?}"
        )))?;

        let (_envelope, recovered) = decoded;

        prop_assert_eq!(recovered.record_kind(), event.record_kind(),
            "record_kind must survive roundtrip");
        prop_assert_eq!(recovered.seq().get(), event.seq().get(),
            "seq must survive roundtrip");
        prop_assert!(recovered.is_valid(), "recovered event must be valid");
        prop_assert_eq!(&recovered, &event, "all event fields must survive roundtrip");
    }

    #[test]
    fn proptest_step_started_roundtrip(
        seq in 0u64..1000u64,
        step_idx in 0u16..100u16,
    ) {
        let max_payload_len = 1024u32;

        let event = vb_storage::JournalEvent::StepStarted {
            run: vb_core::RunId::new(99),
            seq: vb_storage::EventSeq::new(seq),
            step: vb_core::StepIdx::new(step_idx),
            attempt: 1,
        };

        let encoded = vb_storage::encode_record(
            MAGIC_JOURNAL_EVENT,
            event.record_kind(),
            event.seq().get(),
            &event,
            max_payload_len,
        ).map_err(|error| TestCaseError::fail(format!(
            "encode must succeed: {error:?}"
        )))?;

        let decoded = vb_storage::decode_record::<vb_storage::JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            max_payload_len,
        ).map_err(|error| TestCaseError::fail(format!(
            "roundtrip decode must succeed: {error:?}"
        )))?;

        let (_envelope, recovered) = decoded;
        prop_assert!(recovered.is_valid(), "recovered event must be valid");
        prop_assert_eq!(&recovered, &event, "all event fields must survive roundtrip");
    }
}
