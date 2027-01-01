#[cfg(kani)]
mod kani_batch_state_ps004 {
    use crate::error::JournalError;
    use crate::events::JournalEvent;
    use crate::queue::BatchBuilder;
    use crate::types::EventSeq;
    use vb_core::{RunId, WorkflowDigest};

    fn event(seq: u64) -> JournalEvent {
        JournalEvent::RunKilled {
            run: RunId::new(1),
            seq: EventSeq::new(seq),
            attempt: 1,
        }
    }

    #[kani::proof]
    fn check_new_batch_is_empty() {
        let batch = BatchBuilder::new();
        assert!(batch.is_empty());
        assert_eq!(batch.len(), 0);
        assert_eq!(batch.cap(), crate::constants::MAX_BATCH_COUNT);
    }

    #[kani::proof]
    fn check_queue_full_is_idempotent() {
        let mut batch = BatchBuilder::with_capacity(0);
        assert!(matches!(batch.push(event(0)), Err(JournalError::QueueFull)));
        assert!(matches!(batch.push(event(1)), Err(JournalError::QueueFull)));
        assert!(batch.is_empty());
    }

    #[kani::proof]
    // At most one RunKilled is retained. Dropping the batch visits this
    // one scalar-only event and the exit check. QueueFull owns no data.
    #[kani::unwind(2)]
    fn check_error_variants_for_state_preservation() {
        let seq = kani::any();
        let mut batch = BatchBuilder::with_capacity(1);
        assert!(batch.push(event(seq)).is_ok());
        assert!(matches!(
            batch.push(event(kani::any())),
            Err(JournalError::QueueFull)
        ));
        assert!(matches!(batch.as_slice(), [entry] if entry.seq().get() == seq));
    }

    #[kani::proof]
    #[cfg_attr(
        target_arch = "x86_64",
        kani::stub(std::arch::x86_64::__cpuid_count, crate::kani_codec::no_cpu_features)
    )]
    fn check_encode_record_deterministic() {
        use crate::codec::encode_record;
        use crate::constants::{MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES};
        use crate::records::RecordKind;

        let event = JournalEvent::RunAccepted {
            run: RunId::new(42),
            seq: EventSeq::new(7),
            workflow: WorkflowDigest::from_bytes([0xAAu8; 32]),
        };

        let r1 = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            7,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        let r2 = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            7,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        match (&r1, &r2) {
            (Ok(v1), Ok(v2)) => {
                assert_eq!(v1, v2, "encode_record must be deterministic");
                assert_eq!(v1.len(), v2.len());
            }
            (Err(_), Err(_)) => panic!("neither encoding succeeded"),
            _ => panic!("encode_record non-deterministic: r1={r1:?}, r2={r2:?}"),
        }
    }
}
