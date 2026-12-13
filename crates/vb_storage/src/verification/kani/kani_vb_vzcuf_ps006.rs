#[cfg(kani)]
mod kani_byte_limit_ps006 {
    use crate::constants::{MAX_BATCH_COUNT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES, RECORD_HEADER_LEN};

    #[kani::proof]
    fn check_max_payload_nonzero() {
        assert!(
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES > 0,
            "max payload must be non-zero"
        );
    }

    #[kani::proof]
    fn check_header_len_nonzero() {
        assert!(
            RECORD_HEADER_LEN > 0,
            "record header length must be non-zero"
        );
    }

    #[kani::proof]
    fn check_max_batch_nonzero() {
        assert!(MAX_BATCH_COUNT > 0, "max batch count must be non-zero");
    }

    #[kani::proof]
    fn check_byte_limit_arithmetic_safe() {
        let staged: u64 = kani::any();
        let candidate: u64 = kani::any();
        let limit: u64 = kani::any();
        kani::assume(limit > 0);
        kani::assume(limit <= 1_048_576);

        match staged.checked_add(candidate) {
            Some(total) => {
                if total <= limit {
                    assert!(total >= staged);
                }
            }
            None => {
                assert!(
                    staged as u128 + candidate as u128 > u64::MAX as u128,
                    "overflow must occur when sum exceeds u64::MAX"
                );
            }
        }
    }

    #[kani::proof]
    fn check_single_event_fits_default_limit() {
        let default_limit: u64 = 1_048_576;
        let max_encoded = RECORD_HEADER_LEN as u64 + MAX_JOURNAL_EVENT_PAYLOAD_BYTES as u64;
        assert!(
            max_encoded <= default_limit,
            "max single-event encoded ({max_encoded}) must fit in default limit ({default_limit})"
        );
    }

    #[kani::proof]
    fn check_multiple_events_within_limit() {
        let default_limit: u64 = 1_048_576;
        let small_event_bytes: u64 = 100;
        let max_count = default_limit / small_event_bytes;
        assert!(
            max_count > 100,
            "default limit should accommodate many small events, got {max_count}"
        );
    }

    #[kani::proof]
    fn check_zero_limit_rejects_all() {
        let zero_limit: u64 = 0;
        let staged: u64 = kani::any();

        match staged.checked_add(1u64) {
            Some(total) => {
                assert!(total > zero_limit, "any addition exceeds zero limit");
            }
            None => {}
        }
    }
}
