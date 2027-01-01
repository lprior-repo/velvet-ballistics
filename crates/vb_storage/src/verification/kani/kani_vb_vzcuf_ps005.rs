#[cfg(kani)]
mod kani_encoding_ps005 {
    use crate::codec::encode_record;
    use crate::constants::{
        MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES, RECORD_HEADER_LEN,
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
    fn check_encoded_length_minimum() {
        let run: u64 = kani::any();

        let event = JournalEvent::RunAccepted {
            run: RunId::new(run),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0u8; 32]),
        };

        match encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ) {
            Ok(value) => {
                let len = value.len();
                assert!(
                    len >= RECORD_HEADER_LEN as usize,
                    "encoded record len {len} must be >= RECORD_HEADER_LEN (60)"
                );
                assert!(
                    len > RECORD_HEADER_LEN as usize,
                    "encoded record len {len} must be > 60 due to payload content"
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
    fn check_payload_only_underestimates() {
        let event = JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0u8; 32]),
        };

        match encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ) {
            Ok(value) => {
                let full_len = value.len();
                if let Ok(payload_only) = postcard::to_allocvec(&event) {
                    let payload_len = payload_only.len();
                    assert!(
                        full_len > payload_len,
                        "full_len={full_len} must exceed payload_len={payload_len}"
                    );
                    assert_eq!(
                        full_len - payload_len,
                        RECORD_HEADER_LEN as usize,
                        "encoding overhead must be exactly RECORD_HEADER_LEN (60)"
                    );
                }
            }
            Err(_) => panic!("valid RunAccepted record must encode"),
        }
    }

    #[kani::proof]
    #[cfg_attr(
        target_arch = "x86_64",
        kani::stub(std::arch::x86_64::__cpuid_count, crate::kani_codec::no_cpu_features)
    )]
    fn check_multiple_event_kinds_encode() {
        let run = RunId::new(1);

        let events = [
            JournalEvent::RunAccepted {
                run,
                seq: EventSeq::new(0),
                workflow: WorkflowDigest::from_bytes([0u8; 32]),
            },
            JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(1),
                step: vb_core::StepIdx::new(0),
                attempt: 1,
            },
            JournalEvent::StepSucceeded {
                run,
                seq: EventSeq::new(2),
                step: vb_core::StepIdx::new(0),
                output: vb_core::SlotIdx::new(0),
            },
        ];

        for (i, event) in events.iter().enumerate() {
            let kind = event.record_kind();
            match encode_record(
                MAGIC_JOURNAL_EVENT,
                kind,
                i as u64,
                event,
                MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
            ) {
                Ok(value) => {
                    assert!(
                        value.len() >= RECORD_HEADER_LEN as usize,
                        "event kind {i}: encoded len {} < RECORD_HEADER_LEN",
                        value.len()
                    );
                }
                Err(_) => panic!("valid RunAccepted record must encode"),
            }
        }
    }

    #[kani::proof]
    fn check_max_encoded_fits_u64() {
        use crate::constants::RECORD_HEADER_LEN;
        assert!(matches!(
            crate::codec::payload::payload_len_u32(
                MAX_JOURNAL_EVENT_PAYLOAD_BYTES as usize,
                MAX_JOURNAL_EVENT_PAYLOAD_BYTES
            ),
            Ok(MAX_JOURNAL_EVENT_PAYLOAD_BYTES)
        ));
        let max_encoded = RECORD_HEADER_LEN as u64 + MAX_JOURNAL_EVENT_PAYLOAD_BYTES as u64;
        assert!(
            max_encoded < u64::MAX,
            "max encoded = {max_encoded}, must be < u64::MAX"
        );
    }

    #[kani::proof]
    fn check_record_kind_mapping() {
        let event = JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0u8; 32]),
        };
        let kind = event.record_kind();
        assert_eq!(kind.id(), 10u16, "RunAccepted wire kind is 10");
    }
}
