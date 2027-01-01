#[cfg(kani)]
mod kani_admission_ps001 {
    use crate::codec::encode_record;
    use crate::constants::{
        MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES, RECORD_HEADER_LEN,
    };
    use crate::events::JournalEvent;
    use crate::records::RecordKind;
    use crate::types::EventSeq;
    use vb_core::{RunId, WorkflowDigest};

    fn make_minimal_event(run: u64, seq: u64) -> JournalEvent {
        JournalEvent::RunAccepted {
            run: RunId::new(run),
            seq: EventSeq::new(seq),
            workflow: WorkflowDigest::from_bytes([0u8; 32]),
        }
    }

    #[kani::proof]
    #[cfg_attr(
        target_arch = "x86_64",
        kani::stub(std::arch::x86_64::__cpuid_count, crate::kani_codec::no_cpu_features)
    )]
    fn check_encode_record_minimum_length() {
        let run: u64 = kani::any();
        let event = make_minimal_event(run, 0);

        match encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ) {
            Ok(value) => {
                let len = value.len() as u64;
                assert!(
                    len >= RECORD_HEADER_LEN as u64,
                    "encoded record must be at least RECORD_HEADER_LEN (60) bytes, got {len}"
                );
                assert!(
                    len <= RECORD_HEADER_LEN as u64 + MAX_JOURNAL_EVENT_PAYLOAD_BYTES as u64,
                    "encoded length {len} exceeds theoretical max"
                );
            }
            Err(_) => panic!("valid RunAccepted record must encode"),
        }
    }

    #[kani::proof]
    #[cfg_attr(
        target_arch = "x86_64",
        kani::stub(std::arch::x86_64::__cpuid_count, crate::kani_codec::no_cpu_features)
    )]
    fn check_encode_record_includes_header() {
        let run: u64 = kani::any();

        let event = make_minimal_event(run, 0);
        match encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ) {
            Ok(value) => {
                assert!(
                    value.len() as u64 > RECORD_HEADER_LEN as u64,
                    "encoded value.len() must exceed RECORD_HEADER_LEN due to payload"
                );
            }
            Err(_) => panic!("valid RunAccepted record must encode"),
        }
    }
}
