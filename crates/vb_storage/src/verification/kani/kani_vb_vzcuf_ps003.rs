#[cfg(kani)]
mod kani_errors_ps003 {
    use crate::codec::payload::payload_len_u32;
    use crate::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES;
    use crate::error::JournalError;
    use crate::types::EventSeq;
    use core::mem::ManuallyDrop;
    use vb_core::RunId;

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
    #[kani::unwind(1)]
    fn check_encode_record_error_is_payload_too_large() {
        let len = kani::any::<u32>().max(1);
        let result = ManuallyDrop::new(payload_len_u32(len as usize, 0));
        assert!(
            matches!(*result, Err(JournalError::PayloadTooLarge {len: actual, max: 0}) if actual == len)
        );
    }

    #[kani::proof]
    #[kani::unwind(1)]
    fn check_valid_encode_produces_ok() {
        let len = kani::any::<u32>() % (MAX_JOURNAL_EVENT_PAYLOAD_BYTES + 1);
        let result = ManuallyDrop::new(payload_len_u32(
            len as usize,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ));
        assert!(matches!(*result, Ok(actual) if actual == len));
        kani::cover!(
            len == MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
            "exactly at journal limit"
        );
    }

    #[kani::proof]
    // The fixed values format to 37 ASCII bytes. Include one exit check
    // for the complete diagnostic.
    #[kani::unwind(38)]
    fn check_payload_too_large_carries_fields() {
        let err = JournalError::PayloadTooLarge {
            len: 5000,
            max: 1000,
        };
        let msg = format!("{err}");
        assert!(msg == "record payload too large: 5000 > 1000");
    }

    #[kani::proof]
    // Include one exit check for the 28-byte ASCII diagnostic.
    #[kani::unwind(29)]
    fn check_queue_full_error_message() {
        let err = JournalError::QueueFull;
        let msg = format!("{err}");
        assert!(msg == "journal writer queue is full");
    }
}
