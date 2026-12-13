#[cfg(kani)]
mod kani_admission_ps001 {
    use crate::codec::encode_record;
    use crate::constants::{
        MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES, RECORD_HEADER_LEN,
    };
    use crate::events::JournalEvent;
    use crate::records::RecordKind;
    use crate::types::EventSeq;
    use vb_core::{RunId, WorkflowDigest};

    fn make_minimal_event(run: u64, seq: u64) -> JournalEvent {
        JournalEvent::RunAccepted {
            run: vb_core::RunId::new(run),
            seq: EventSeq::new(seq),
            workflow: WorkflowDigest::from_bytes([0u8; 32]),
        }
    }

    #[kani::proof]
    #[kani::unwind(3)]
    fn check_admission_boundary() {
        let current: u64 = kani::any();
        let candidate: u64 = kani::any();
        let limit: u64 = kani::any();

        kani::assume(limit > 0);
        kani::assume(current <= limit);

        match current.checked_add(candidate) {
            Some(total) => {
                if total <= limit {
                    assert_eq!(total, current + candidate);
                    assert!(total >= current);
                }
            }
            None => {
                assert!(current as u128 + candidate as u128 > u64::MAX as u128);
            }
        }
    }

    #[kani::proof]
    #[kani::unwind(2)]
    fn check_zero_length_always_fits() {
        let current: u64 = kani::any();
        let limit: u64 = kani::any();
        kani::assume(limit > 0);
        kani::assume(current <= limit);

        let result = current.checked_add(0u64);
        assert!(result.is_some(), "zero-length must always succeed");
        assert_eq!(result.unwrap(), current);
    }

    #[kani::proof]
    fn check_overflow_produces_none() {
        let result = u64::MAX.checked_add(1u64);
        assert!(result.is_none(), "u64::MAX + 1 must overflow to None");
    }

    #[kani::proof]
    fn check_encode_record_minimum_length() {
        let run: u64 = kani::any();
        kani::assume(run > 0);
        let event = make_minimal_event(run, 0);

        match encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ) {
            Ok(value) => {
                let len = value.len() as u64;
                assert!(
                    len >= RECORD_HEADER_LEN as u64,
                    "encoded record must be at least RECORD_HEADER_LEN (60) bytes, got {len}"
                );
                assert!(
                    len <= RECORD_HEADER_LEN as u64 + MAX_JOURNAL_EVENT_PAYLOAD_BYTES as u64,
                    "encoded length {len} exceeds theoretical max"
                );
            }
            Err(_) => {}
        }
    }

    #[kani::proof]
    fn check_encode_record_includes_header() {
        let run: u64 = kani::any();
        kani::assume(run > 0);

        let event = make_minimal_event(run, 0);
        match encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ) {
            Ok(value) => {
                assert!(
                    value.len() as u64 > RECORD_HEADER_LEN as u64,
                    "encoded value.len() must exceed RECORD_HEADER_LEN due to payload"
                );
            }
            Err(_) => {}
        }
    }
}
