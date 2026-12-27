#[cfg(kani)]
mod kani_byte_limit_ps006 {
    use crate::JournalError;
    use crate::batch::DEFAULT_JOURNAL_BATCH_BYTE_LIMIT;
    use crate::codec::payload::payload_len_u32;
    use crate::constants::{MAX_BATCH_COUNT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES, RECORD_HEADER_LEN};
    use crate::queue::BatchBuilder;

    // These checks inspect only scalar or borrowed fields. The codec cannot
    // return an owning error here, so skip drop glue for unrelated errors.
    use core::mem::ManuallyDrop;

    #[kani::proof]
    fn check_max_payload_nonzero() {
        assert!(matches!(
            (*ManuallyDrop::new(payload_len_u32(1, MAX_JOURNAL_EVENT_PAYLOAD_BYTES))),
            Ok(1)
        ));
        assert!(
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES > 0,
            "max payload must be non-zero"
        );
    }

    #[kani::proof]
    // Slice prefix selection is loop-free, including the flat EOF error.
    #[kani::unwind(1)]
    fn check_header_len_nonzero() {
        let bytes = [0; crate::constants::RECORD_HEADER_BYTES];
        assert!(
            matches!((*ManuallyDrop::new(crate::codec::header::header_prefix_for_crc(&bytes))), Ok(prefix) if prefix.len() + 4 == RECORD_HEADER_LEN as usize)
        );
        assert!(
            RECORD_HEADER_LEN > 0,
            "record header length must be non-zero"
        );
    }

    #[kani::proof]
    fn check_max_batch_nonzero() {
        assert_eq!(BatchBuilder::new().cap(), MAX_BATCH_COUNT);
        assert!(MAX_BATCH_COUNT > 0, "max batch count must be non-zero");
    }

    #[kani::proof]
    fn check_byte_limit_arithmetic_safe() {
        let size: usize = kani::any();
        let limit: u32 = kani::any();
        match *ManuallyDrop::new(payload_len_u32(size, limit)) {
            Ok(len) => {
                assert_eq!(len as usize, size);
                assert!(len <= limit);
            }
            Err(JournalError::PayloadTooLarge { len, max }) => {
                assert!(size > limit as usize);
                assert_eq!(max, limit);
                assert_eq!(len as usize, size.min(u32::MAX as usize));
            }
            Err(_) => panic!("unexpected payload limit error"),
        }
    }

    #[kani::proof]
    fn check_single_event_fits_default_limit() {
        // PS007 counts the header in the batch, but not in the codec payload cap.
        let available = DEFAULT_JOURNAL_BATCH_BYTE_LIMIT - u64::from(RECORD_HEADER_LEN);
        let Ok(limit) = u32::try_from(available) else {
            panic!("batch limit must fit the wire length")
        };
        assert!(
            matches!((*ManuallyDrop::new(payload_len_u32(limit as usize, limit))), Ok(n) if n == limit)
        );
        assert!(matches!(
            (*ManuallyDrop::new(payload_len_u32(limit as usize + 1, limit))),
            Err(JournalError::PayloadTooLarge { .. })
        ));
        assert_eq!(
            u64::from(limit) + u64::from(RECORD_HEADER_LEN),
            DEFAULT_JOURNAL_BATCH_BYTE_LIMIT
        );
    }

    #[kani::proof]
    fn check_multiple_events_within_limit() {
        let max_count = DEFAULT_JOURNAL_BATCH_BYTE_LIMIT / 100;
        assert!(max_count > 100);
        assert!(BatchBuilder::new().cap() > 100);
    }

    #[kani::proof]
    fn check_zero_limit_rejects_all() {
        let size: usize = kani::any();
        match *ManuallyDrop::new(payload_len_u32(size, 0)) {
            Ok(len) => assert!(size == 0 && len == 0),
            Err(JournalError::PayloadTooLarge { max: 0, .. }) => assert_ne!(size, 0),
            Err(_) => panic!("unexpected zero-limit error"),
        }
    }
}
