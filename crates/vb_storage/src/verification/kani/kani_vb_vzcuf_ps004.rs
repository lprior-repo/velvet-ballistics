#[cfg(kani)]
mod kani_batch_state_ps004 {
    use crate::error::JournalError;
    use crate::events::JournalEvent;
    use crate::queue::BatchBuilder;
    use crate::types::EventSeq;
    use vb_core::RunId;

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
    #[kani::unwind(3)]
    fn check_encode_record_deterministic() {
        use crate::codec::payload::frame_payload;
        let header: [u8; 60] = kani::any();
        let payload: [u8; 8] = kani::any();
        let first = frame_payload(&header, &payload, 68);
        let second = frame_payload(&header, &payload, 68);
        // Every possible position, independent of allocation identity.
        let i = kani::any::<usize>() % 68;
        assert!(first.len() == 68 && second.len() == 68);
        assert!(first[i] == second[i]);
        assert!(first[i] == if i < 60 { header[i] } else { payload[i - 60] });
    }
}
