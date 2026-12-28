#[cfg(kani)]
mod kani_overflow_ps002 {
    // These checks inspect only scalar or borrowed fields. The codec cannot
    // return an owning error here, so skip drop glue for unrelated errors.
    use core::mem::ManuallyDrop;

    #[kani::proof]
    #[kani::unwind(1)]
    fn check_encode_record_no_panic() {
        use crate::codec::payload::record_capacity;
        // All machine lengths, including the first impossible allocation size.
        let len: usize = kani::any();
        match record_capacity(len) {
            Some(total) => assert!(total >= len && total - len == 60),
            None => assert!(len > usize::MAX - 60),
        }
        kani::cover!(len == usize::MAX - 59, "first addition overflow");
    }

    #[kani::proof]
    fn check_max_encoded_fits_in_u64() {
        use crate::constants::{MAX_JOURNAL_EVENT_PAYLOAD_BYTES, RECORD_HEADER_LEN};

        assert!(matches!(
            *ManuallyDrop::new(crate::codec::payload::payload_len_u32(
                MAX_JOURNAL_EVENT_PAYLOAD_BYTES as usize,
                MAX_JOURNAL_EVENT_PAYLOAD_BYTES
            )),
            Ok(MAX_JOURNAL_EVENT_PAYLOAD_BYTES)
        ));
        let max_encoded = RECORD_HEADER_LEN as u64 + MAX_JOURNAL_EVENT_PAYLOAD_BYTES as u64;
        assert!(
            max_encoded < u64::MAX,
            "max encoded (header + payload) must fit in u64: {max_encoded}"
        );
    }
}
