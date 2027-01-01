#[cfg(kani)]
mod kani_duplicate_ps009 {
    use crate::codec::encode_record;
    use crate::constants::{
        JOURNAL_KEY_BYTES, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    };
    use crate::events::JournalEvent;
    use crate::records::RecordKind;
    use crate::types::EventSeq;
    use vb_core::{RunId, WorkflowDigest};

    #[kani::proof]
    #[cfg_attr(
        target_arch = "x86_64",
        kani::stub(std::arch::x86_64::__cpuid_count, crate::kani_codec::no_cpu_features)
    )]
    fn check_same_event_same_encoding() {
        let event = JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0xABu8; 32]),
        };

        let r1 = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        let r2 = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        match (r1, r2) {
            (Ok(v1), Ok(v2)) => {
                assert_eq!(v1, v2);
                assert_eq!(v1.len(), v2.len());

                use crate::constants::RECORD_HEADER_LEN;
                assert!(v1.len() as u64 > RECORD_HEADER_LEN as u64);
            }
            _ => panic!("both valid events must encode"),
        }
    }

    #[kani::proof]
    #[cfg_attr(
        target_arch = "x86_64",
        kani::stub(std::arch::x86_64::__cpuid_count, crate::kani_codec::no_cpu_features)
    )]
    fn check_different_events_different_encoding() {
        let e1 = JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0x11u8; 32]),
        };
        let e2 = JournalEvent::RunAccepted {
            run: RunId::new(2),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0x22u8; 32]),
        };

        let r1 = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &e1,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        let r2 = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &e2,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        match (r1, r2) {
            (Ok(v1), Ok(v2)) => {
                assert_ne!(
                    v1, v2,
                    "different events must produce different encoded output"
                );
            }
            _ => panic!("both valid events must encode"),
        }
    }

    #[kani::proof]
    fn check_journal_key_bytes_valid() {
        let run = RunId::new(1);
        let key = crate::keys::run_event_key(run, EventSeq::new(0));
        assert!(
            matches!(key, Ok(bytes) if bytes.len() == JOURNAL_KEY_BYTES && bytes[0] == crate::constants::PREFIX_RUN_EVENT)
        );
        assert!(JOURNAL_KEY_BYTES > 0, "journal key bytes must be non-zero");
        assert!(JOURNAL_KEY_BYTES <= 256, "journal key bytes too large");
    }
}
