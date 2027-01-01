#[cfg(kani)]
mod kani_overflow_ps002 {
    // These checks inspect only scalar or borrowed fields. The codec cannot
    // return an owning error here, so skip drop glue for unrelated errors.
    use core::mem::ManuallyDrop;

    #[kani::proof]
    #[cfg_attr(
        target_arch = "x86_64",
        kani::stub(std::arch::x86_64::__cpuid_count, crate::kani_codec::no_cpu_features)
    )]
    fn check_encode_record_no_panic() {
        use crate::codec::encode_record;
        use crate::constants::{MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES};
        use crate::events::JournalEvent;
        use crate::records::RecordKind;
        use crate::types::EventSeq;
        use vb_core::{RunId, WorkflowDigest};

        let run: u64 = kani::any();
        let seq: u64 = kani::any();

        let event = JournalEvent::RunAccepted {
            run: RunId::new(run),
            seq: EventSeq::new(seq),
            workflow: WorkflowDigest::from_bytes([0u8; 32]),
        };

        let result = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            seq,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        assert!(result.is_ok());
    }

    #[kani::proof]
    fn check_max_encoded_fits_in_u64() {
        use crate::constants::{MAX_JOURNAL_EVENT_PAYLOAD_BYTES, RECORD_HEADER_LEN};

        assert!(matches!(
            *ManuallyDrop::new(crate::codec::payload::payload_len_u32(
                MAX_JOURNAL_EVENT_PAYLOAD_BYTES as usize,
                MAX_JOURNAL_EVENT_PAYLOAD_BYTES
            )),
            Ok(MAX_JOURNAL_EVENT_PAYLOAD_BYTES)
        ));
        let max_encoded = RECORD_HEADER_LEN as u64 + MAX_JOURNAL_EVENT_PAYLOAD_BYTES as u64;
        assert!(
            max_encoded < u64::MAX,
            "max encoded (header + payload) must fit in u64: {max_encoded}"
        );
    }
}
