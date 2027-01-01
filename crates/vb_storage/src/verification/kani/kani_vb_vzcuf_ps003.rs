#[cfg(kani)]
mod kani_errors_ps003 {
    use crate::codec::encode_record;
    use crate::constants::{
        MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES, RECORD_HEADER_LEN,
    };
    use crate::error::JournalError;
    use crate::events::JournalEvent;
    use crate::records::RecordKind;
    use crate::types::EventSeq;
    use vb_core::{RunId, WorkflowDigest};

    #[kani::proof]
    fn check_error_variants_distinct() {
        let queue = JournalError::QueueFull.diagnostic_code();
        let payload = JournalError::PayloadTooLarge {
            len: kani::any(),
            max: kani::any(),
        }
        .diagnostic_code();
        let duplicate = JournalError::DuplicateEvent {
            run: RunId::new(kani::any()),
            seq: EventSeq::new(kani::any()),
        }
        .diagnostic_code();
        assert_eq!(queue, JournalError::QUEUE_FULL_CODE);
        assert_eq!(payload, JournalError::PAYLOAD_TOO_LARGE_CODE);
        assert_eq!(duplicate, JournalError::DUPLICATE_EVENT_CODE);
        assert_ne!(queue, payload);
        assert_ne!(queue, duplicate);
        assert_ne!(payload, duplicate);
    }

    #[kani::proof]
    fn check_encode_record_error_is_payload_too_large() {
        let event = JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0u8; 32]),
        };

        let result = encode_record(MAGIC_JOURNAL_EVENT, RecordKind::RunAccepted, 0, &event, 0);

        match result {
            Err(JournalError::PayloadTooLarge { .. }) => {}
            Err(e) => {
                panic!("Expected PayloadTooLarge for 0-byte limit, got {e:?}");
            }
            Ok(_) => {
                panic!("Should not succeed with 0-byte payload limit");
            }
        }
    }

    #[kani::proof]
    #[cfg_attr(
        target_arch = "x86_64",
        kani::stub(std::arch::x86_64::__cpuid_count, crate::kani_codec::no_cpu_features)
    )]
    fn check_valid_encode_produces_ok() {
        let run: u64 = kani::any();

        let event = JournalEvent::RunAccepted {
            run: RunId::new(run),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0u8; 32]),
        };

        let result = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        match result {
            Ok(value) => {
                assert!(value.len() >= RECORD_HEADER_LEN as usize);
            }
            Err(_) => panic!("valid RunAccepted record must encode"),
        }
    }

    #[kani::proof]
    // The fixed values format to 37 ASCII bytes. Include one exit check
    // for searches through the complete diagnostic.
    #[kani::unwind(38)]
    fn check_payload_too_large_carries_fields() {
        let err = JournalError::PayloadTooLarge {
            len: 5000,
            max: 1000,
        };
        let msg = format!("{err}");
        assert_eq!(msg, "record payload too large: 5000 > 1000");
        assert!(msg.contains("5000"), "error message missing len: {msg}");
        assert!(msg.contains("1000"), "error message missing max: {msg}");
    }

    #[kani::proof]
    // QueueFull has one fixed 28-byte ASCII diagnostic. A full search
    // traverses at most those bytes plus its exit check.
    #[kani::unwind(29)]
    fn check_queue_full_error_message() {
        let err = JournalError::QueueFull;
        let msg = format!("{err}");
        assert_eq!(msg, "journal writer queue is full");
        assert!(!msg.is_empty(), "QueueFull must have error message");
        assert!(
            msg.contains("full") || msg.contains("queue"),
            "QueueFull message should indicate queue fullness: {msg}"
        );
    }
}
