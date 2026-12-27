#[cfg(kani)]
mod kani_bridge_ps007 {
    use crate::batch::DEFAULT_JOURNAL_BATCH_BYTE_LIMIT;
    use crate::codec::payload::payload_len_u32;
    use crate::constants::MAX_JOURNAL_EVENT_RECORD_BYTES;
    use crate::constants::{MAX_BATCH_COUNT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES, RECORD_HEADER_LEN};
    use crate::queue::BatchBuilder;
    use vb_core::BoundednessPolicy;

    // These checks inspect only scalar or borrowed fields. The codec cannot
    // return an owning error here, so skip drop glue for unrelated errors.
    use core::mem::ManuallyDrop;

    #[kani::proof]
    fn check_storage_constants_well_defined() {
        assert_eq!(BatchBuilder::new().cap(), MAX_BATCH_COUNT);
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
        let core_limit = BoundednessPolicy::DEFAULT.absolute_max_journal_batch_bytes;
        assert_eq!(DEFAULT_JOURNAL_BATCH_BYTE_LIMIT, u64::from(core_limit));
        assert!(DEFAULT_JOURNAL_BATCH_BYTE_LIMIT > 0);
        assert!(
            matches!((*ManuallyDrop::new(payload_len_u32(core_limit as usize, MAX_JOURNAL_EVENT_PAYLOAD_BYTES))), Ok(len) if len == core_limit)
        );
    }

    #[kani::proof]
    fn check_bridge_accommodates_single_event() {
        // The PS007 contract deliberately allows a maximum record to exceed
        // the default batch by one header (ps007_bridge_binding_tests.rs).
        let max = MAX_JOURNAL_EVENT_PAYLOAD_BYTES;
        assert!(
            matches!((*ManuallyDrop::new(payload_len_u32(max as usize, max))), Ok(len) if len == max)
        );
        let full = u64::from(MAX_JOURNAL_EVENT_RECORD_BYTES);
        assert_eq!(full, u64::from(RECORD_HEADER_LEN) + u64::from(max));
        assert_eq!(
            full - DEFAULT_JOURNAL_BATCH_BYTE_LIMIT,
            u64::from(RECORD_HEADER_LEN)
        );
    }

    #[kani::proof]
    fn check_silent_drift_detectable() {
        let core_limit = BoundednessPolicy::DEFAULT.absolute_max_journal_batch_bytes;
        let size: u32 = kani::any();
        assert_eq!(
            (*ManuallyDrop::new(payload_len_u32(size as usize, core_limit))).is_ok(),
            u64::from(size) <= DEFAULT_JOURNAL_BATCH_BYTE_LIMIT
        );
    }

    #[kani::proof]
    fn check_bridge_value_u32_safe() {
        let limit = DEFAULT_JOURNAL_BATCH_BYTE_LIMIT;
        assert!(limit <= u64::from(u32::MAX));
        assert!(
            matches!((*ManuallyDrop::new(payload_len_u32(limit as usize, u32::MAX))), Ok(len) if u64::from(len) == limit)
        );
    }

    #[kani::proof]
    fn check_batch_total_byte_limit() {
        let cap = BatchBuilder::new().cap();
        assert_eq!(cap, MAX_BATCH_COUNT);
        assert!(cap as u64 * 200 > DEFAULT_JOURNAL_BATCH_BYTE_LIMIT);
    }
}
