#[cfg(kani)]
mod kani_guards_ps008 {
    use crate::constants::MAX_BATCH_COUNT;
    use crate::queue::BatchBuilder;

    #[kani::proof]
    fn check_max_batch_count_reasonable() {
        assert_eq!(BatchBuilder::new().cap(), MAX_BATCH_COUNT);
        assert!(MAX_BATCH_COUNT > 0);
        assert!(MAX_BATCH_COUNT <= 100_000, "batch count cap too high");
    }

    #[kani::proof]
    #[cfg_attr(
        target_arch = "x86_64",
        kani::stub(std::arch::x86_64::__cpuid_count, crate::kani_codec::no_cpu_features)
    )]
    fn check_encode_record_max_param() {
        use crate::codec::encode_record;
        use crate::constants::{MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES};
        use crate::events::JournalEvent;
        use crate::records::RecordKind;
        use crate::types::EventSeq;
        use vb_core::{RunId, WorkflowDigest};

        let event = JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0u8; 32]),
        };

        let result = encode_record(MAGIC_JOURNAL_EVENT, RecordKind::RunAccepted, 0, &event, 0);
        assert!(result.is_err(), "zero max must reject");

        let result = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        assert!(result.is_ok(), "adequate max must accept");
    }

    #[kani::proof]
    fn check_encoding_before_admission_necessity() {
        use crate::constants::{RECORD_HEADER_BYTES, RECORD_HEADER_LEN};
        let header = [0; RECORD_HEADER_BYTES];
        assert!(
            matches!(crate::codec::header::header_prefix_for_crc(&header), Ok(prefix) if prefix.len() + 4 == RECORD_HEADER_LEN as usize)
        );
        assert!(
            RECORD_HEADER_LEN > 0,
            "header length must be non-zero for encoding guard"
        );
    }
}
