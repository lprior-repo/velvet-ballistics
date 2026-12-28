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
    #[kani::unwind(1)]
    fn check_encode_record_max_param() {
        use crate::codec::payload::payload_len_u32;
        use core::mem::ManuallyDrop;
        let size: u32 = kani::any();
        let limit: u32 = kani::any();
        let result = ManuallyDrop::new(payload_len_u32(size as usize, limit));
        if size <= limit {
            assert!(matches!(*result, Ok(actual) if actual == size));
        } else {
            assert!(
                matches!(*result, Err(crate::JournalError::PayloadTooLarge {len, max}) if len == size && max == limit)
            );
        }
        kani::cover!(size == limit, "exactly at limit");
        kani::cover!(size > limit && size - limit == 1, "one over limit");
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
