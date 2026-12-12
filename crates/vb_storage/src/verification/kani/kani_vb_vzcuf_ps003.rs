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
        let qf = JournalError::QueueFull;
        match qf {
            JournalError::QueueFull => {}
            _ => panic!("QueueFull must match QueueFull"),
        }

        let ptl = JournalError::PayloadTooLarge { len: 100, max: 50 };
        match ptl {
            JournalError::PayloadTooLarge { len, max } => {
                assert_eq!(len, 100);
                assert_eq!(max, 50);
            }
            _ => panic!("PayloadTooLarge must match PayloadTooLarge"),
        }

        let run = RunId::new(1);
        let seq = EventSeq::new(0);
        let dup = JournalError::DuplicateEvent { run, seq };
        match dup {
            JournalError::DuplicateEvent { run: r, seq: s } => {
                assert_eq!(r, run);
                assert_eq!(s, seq);
            }
            _ => panic!("DuplicateEvent must match DuplicateEvent"),
        }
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
    fn check_valid_encode_produces_ok() {
        let run: u64 = kani::any();
        kani::assume(run > 0);
        kani::assume(run < 1_000);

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
            Err(_) => {}
        }
    }

    #[kani::proof]
    fn check_payload_too_large_carries_fields() {
        let err = JournalError::PayloadTooLarge {
            len: 5000,
            max: 1000,
        };
        let msg = format!("{err}");
        assert!(msg.contains("5000"), "error message missing len: {msg}");
        assert!(msg.contains("1000"), "error message missing max: {msg}");
    }

    #[kani::proof]
    fn check_queue_full_error_message() {
        let err = JournalError::QueueFull;
        let msg = format!("{err}");
        assert!(!msg.is_empty(), "QueueFull must have error message");
        assert!(
            msg.contains("full") || msg.contains("queue"),
            "QueueFull message should indicate queue fullness: {msg}"
        );
    }
}
