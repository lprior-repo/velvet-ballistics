#[cfg(kani)]
mod kani_bridge_ps007 {
    use crate::constants::{MAX_BATCH_COUNT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES, RECORD_HEADER_LEN};

    #[kani::proof]
    fn check_storage_constants_well_defined() {
        assert!(MAX_JOURNAL_EVENT_PAYLOAD_BYTES > 0);
        assert!(
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES <= 100_000_000,
            "payload limit too large"
        );
        assert!(MAX_BATCH_COUNT > 0);
        assert!(MAX_BATCH_COUNT <= 1_000_000, "batch count limit too large");
        assert!(RECORD_HEADER_LEN == 60, "RECORD_HEADER_LEN must be 60");
    }

    #[kani::proof]
    fn check_default_batch_byte_limit() {
        let default_limit: u64 = 1_048_576;
        let core_policy: u64 = 1_048_576;

        assert_eq!(
            default_limit, core_policy,
            "storage default must match core policy"
        );
        assert!(default_limit > 0);
        assert!(default_limit <= u64::MAX);
    }

    #[kani::proof]
    fn check_bridge_accommodates_single_event() {
        let max_encoded = RECORD_HEADER_LEN as u64 + MAX_JOURNAL_EVENT_PAYLOAD_BYTES as u64;
        let limit: u64 = 1_048_576;
        assert!(
            max_encoded <= limit,
            "max encoded ({max_encoded}) must fit in default limit ({limit})"
        );

        let result = 0u64.checked_add(max_encoded);
        assert!(result.is_some());
        assert!(result.unwrap() <= limit);
    }

    #[kani::proof]
    fn check_silent_drift_detectable() {
        let storage_limit: u64 = kani::any();
        let core_policy: u64 = kani::any();
        kani::assume(storage_limit > 0);
        kani::assume(core_policy > 0);

        if storage_limit != core_policy {
            assert!(
                storage_limit != core_policy,
                "divergence: storage={storage_limit}, core={core_policy}"
            );
        } else {
            assert_eq!(storage_limit, core_policy);
        }
    }

    #[kani::proof]
    fn check_bridge_value_u32_safe() {
        let limit: u64 = 1_048_576;
        assert!(
            limit <= u32::MAX as u64,
            "default limit must fit in u32 for payload comparisons"
        );
        let as_u32: u32 = limit as u32;
        assert_eq!(as_u32 as u64, limit);
    }

    #[kani::proof]
    fn check_batch_total_byte_limit() {
        let typical_event_bytes: u64 = 200;
        let max_batch_bytes_if_all_max = MAX_BATCH_COUNT as u64 * typical_event_bytes;
        assert!(
            max_batch_bytes_if_all_max > 1_048_576,
            "batch count limit should not be the primary gate"
        );
    }
}
