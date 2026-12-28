#[cfg(kani)]
mod kani_admission_ps001 {
    use crate::codec::payload::{frame_payload, record_capacity};
    use crate::constants::{MAX_JOURNAL_EVENT_PAYLOAD_BYTES, RECORD_HEADER_BYTES};

    #[kani::proof]
    #[kani::unwind(1)]
    fn check_encode_record_minimum_length() {
        let len = kani::any::<u32>() % (MAX_JOURNAL_EVENT_PAYLOAD_BYTES + 1);
        let capacity = record_capacity(len as usize);
        assert!(
            matches!(capacity, Some(n) if n >= 60 && n <= 60 + MAX_JOURNAL_EVENT_PAYLOAD_BYTES as usize && n - 60 == len as usize)
        );
        kani::cover!(
            len == MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
            "largest admitted payload"
        );
    }

    #[kani::proof]
    #[kani::unwind(3)]
    fn check_encode_record_includes_header() {
        let header: [u8; RECORD_HEADER_BYTES] = kani::any();
        let payload = [kani::any::<u8>()];
        let frame = frame_payload(&header, &payload, RECORD_HEADER_BYTES + 1);
        let i = kani::any::<usize>() % RECORD_HEADER_BYTES;
        assert!(frame.len() == 61 && frame[i] == header[i] && frame[60] == payload[0]);
    }
}
