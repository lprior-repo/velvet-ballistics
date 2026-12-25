pub(crate) fn storage_event_bytes(event: &JournalEvent) -> RuntimeResult<u64> {
    let encoded = postcard::to_allocvec(event).map_err(|_| RuntimeError::EncodeFailed)?;
    u64::try_from(encoded.len()).map_err(|_| RuntimeError::EncodeFailed)
}

pub(crate) fn charged_batch_bytes(
    journal: &dyn RuntimeJournal,
    events: &[RuntimeJournalEvent],
    start_seq: EventSeq,
) -> RuntimeResult<u64> {
    charged_attempt_bytes(journal, events, start_seq, NonZeroU16::MIN)
}

pub(crate) fn charged_attempt_bytes(
    journal: &dyn RuntimeJournal,
    events: &[RuntimeJournalEvent],
    start_seq: EventSeq,
    attempt: NonZeroU16,
) -> RuntimeResult<u64> {
    let storage_backed = journal.storage_journal().is_some();
    let mut seq = start_seq;
    let mut total = 0_u64;
    for event in events {
        let bytes = if storage_backed {
            let storage = journal.convert_to_storage_event(event.clone(), seq)?;
            storage_event_bytes(&with_run_attempt(storage, attempt))?
        } else {
            let encoded = postcard::to_allocvec(event).map_err(|_| RuntimeError::EncodeFailed)?;
            u64::try_from(encoded.len()).map_err(|_| RuntimeError::EncodeFailed)?
        };
        total = total.checked_add(bytes).ok_or(RuntimeError::EncodeFailed)?;
        seq = EventSeq::new(
            seq.get()
                .checked_add(1)
                .ok_or(vb_storage::JournalError::SequenceOverflow)?,
        );
    }
    Ok(total)
}
