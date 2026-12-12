#[cfg(kani)]
mod kani_overflow_ps002 {
    #[kani::proof]
    fn check_checked_add_safety() {
        let a: u64 = kani::any();
        let b: u64 = kani::any();

        match a.checked_add(b) {
            Some(total) => {
                assert_eq!(total, a + b);
            }
            None => {
                assert!(
                    a as u128 + b as u128 > u64::MAX as u128,
                    "overflow must occur exactly when a + b > u64::MAX"
                );
            }
        }
    }

    #[kani::proof]
    fn check_admission_safe() {
        let staged: u64 = kani::any();
        let candidate: u64 = kani::any();
        let limit: u64 = kani::any();
        kani::assume(limit > 0);

        match staged.checked_add(candidate) {
            Some(total) => {
                if total <= limit {
                    assert!(total >= staged);
                }
            }
            None => {}
        }
    }

    #[kani::proof]
    fn check_u32_to_u64_widening_safe() {
        let n: u32 = kani::any();
        let wide: u64 = n as u64;
        assert_eq!(wide as u32, n, "u32->u64->u32 roundtrip must be exact");
        assert!(wide <= u32::MAX as u64);
    }

    #[kani::proof]
    fn check_usize_to_u64_safe() {
        let n: usize = kani::any();
        kani::assume(n <= u64::MAX as usize);
        let wide: u64 = n as u64;
        assert_eq!(
            wide as usize, n,
            "usize->u64->usize roundtrip within u64 range"
        );
    }

    #[kani::proof]
    fn check_encode_record_no_panic() {
        use crate::codec::encode_record;
        use crate::constants::{MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES};
        use crate::events::JournalEvent;
        use crate::records::RecordKind;
        use crate::types::EventSeq;
        use vb_core::{RunId, WorkflowDigest};

        let run: u64 = kani::any();
        kani::assume(run > 0);
        kani::assume(run < 1_000_000);
        let seq: u64 = kani::any();
        kani::assume(seq < 100_000);

        let event = JournalEvent::RunAccepted {
            run: RunId::new(run),
            seq: EventSeq::new(seq),
            workflow: WorkflowDigest::from_bytes([0u8; 32]),
        };

        let _result = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            seq,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
    }

    #[kani::proof]
    fn check_max_encoded_fits_in_u64() {
        use crate::constants::{MAX_JOURNAL_EVENT_PAYLOAD_BYTES, RECORD_HEADER_LEN};

        let max_encoded = RECORD_HEADER_LEN as u64 + MAX_JOURNAL_EVENT_PAYLOAD_BYTES as u64;
        assert!(
            max_encoded < u64::MAX,
            "max encoded (header + payload) must fit in u64: {max_encoded}"
        );
    }
}
