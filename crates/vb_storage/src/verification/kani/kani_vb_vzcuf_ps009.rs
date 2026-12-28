#[cfg(kani)]
mod kani_duplicate_ps009 {
    use crate::codec::payload::frame_payload;
    use crate::constants::JOURNAL_KEY_BYTES;
    use crate::types::EventSeq;
    use vb_core::RunId;

    #[kani::proof]
    #[kani::unwind(3)]
    fn check_same_event_same_encoding() {
        let header: [u8; 60] = kani::any();
        let bytes: [u8; 32] = kani::any();
        let first = frame_payload(&header, &bytes, 92);
        let second = frame_payload(&header, &bytes, 92);
        let i = kani::any::<usize>() % 92;
        assert!(first.len() == 92 && second.len() == 92 && first[i] == second[i]);
        assert!(second[i] == if i < 60 { header[i] } else { bytes[i - 60] });
    }

    #[kani::proof]
    #[kani::unwind(3)]
    fn check_different_events_different_encoding() {
        // Even a digest collision cannot hide a changed byte in the body.
        let header: [u8; 60] = kani::any();
        let left: [u8; 32] = kani::any();
        let mut right = left;
        let i = kani::any::<usize>() % left.len();
        right[i] ^= kani::any::<u8>().max(1);
        let first = frame_payload(&header, &left, 92);
        let second = frame_payload(&header, &right, 92);
        assert!(first.len() == 92 && second.len() == 92);
        assert!(first[60 + i] == left[i] && second[60 + i] == right[i]);
        assert!(first[60 + i] != second[60 + i]);
    }

    #[kani::proof]
    fn check_journal_key_bytes_valid() {
        let run = RunId::new(1);
        let key = crate::keys::run_event_key(run, EventSeq::new(0));
        assert!(
            matches!(key, Ok(bytes) if bytes.len() == JOURNAL_KEY_BYTES && bytes[0] == crate::constants::PREFIX_RUN_EVENT)
        );
        assert!(JOURNAL_KEY_BYTES > 0, "journal key bytes must be non-zero");
        assert!(JOURNAL_KEY_BYTES <= 256, "journal key bytes too large");
    }
}
