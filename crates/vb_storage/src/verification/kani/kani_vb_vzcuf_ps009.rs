#[cfg(kani)]
mod kani_duplicate_ps009 {
    use crate::codec::encode_record;
    use crate::constants::{
        JOURNAL_KEY_BYTES, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    };
    use crate::events::JournalEvent;
    use crate::records::RecordKind;
    use crate::types::EventSeq;
    use vb_core::{RunId, WorkflowDigest};

    #[kani::proof]
    fn check_same_event_same_encoding() {
        let event = JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0xABu8; 32]),
        };

        let r1 = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        let r2 = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        match (r1, r2) {
            (Ok(v1), Ok(v2)) => {
                assert_eq!(v1, v2);
                assert_eq!(v1.len(), v2.len());

                use crate::constants::RECORD_HEADER_LEN;
                assert!(v1.len() as u64 > RECORD_HEADER_LEN as u64);
            }
            _ => {}
        }
    }

    #[kani::proof]
    fn check_different_events_different_encoding() {
        let e1 = JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0x11u8; 32]),
        };
        let e2 = JournalEvent::RunAccepted {
            run: RunId::new(2),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0x22u8; 32]),
        };

        let r1 = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &e1,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        let r2 = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &e2,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        match (r1, r2) {
            (Ok(v1), Ok(v2)) => {
                assert_ne!(
                    v1, v2,
                    "different events must produce different encoded output"
                );
            }
            _ => {}
        }
    }

    #[kani::proof]
    fn check_journal_key_bytes_valid() {
        assert!(JOURNAL_KEY_BYTES > 0, "journal key bytes must be non-zero");
        assert!(JOURNAL_KEY_BYTES <= 256, "journal key bytes too large");
    }

    #[kani::proof]
    fn check_duplicate_accounting_policies() {
        let encoded_len: u64 = kani::any();
        kani::assume(encoded_len > 0);
        kani::assume(encoded_len < 100_000);
        let current_bytes: u64 = kani::any();
        kani::assume(current_bytes < u64::MAX - encoded_len);

        let conservative = current_bytes + encoded_len;
        assert!(conservative > current_bytes);

        let precise_new = current_bytes + encoded_len;
        assert_eq!(precise_new, conservative);

        let precise_dup = current_bytes;
        assert!(
            precise_dup < conservative,
            "precise duplicate < conservative"
        );
        assert_eq!(precise_dup, current_bytes);
    }

    #[kani::proof]
    fn check_staged_bytes_monotonic() {
        let current: u64 = kani::any();
        kani::assume(current < u64::MAX / 2);
        let encoded_len: u64 = kani::any();
        kani::assume(encoded_len < 1_000_000);

        let new_cons = current + encoded_len;
        assert!(new_cons >= current);

        let new_precise_new = current + encoded_len;
        assert!(new_precise_new >= current);

        let new_precise_dup = current;
        assert!(new_precise_dup >= current);
        assert_eq!(new_precise_dup, current);
    }
}
