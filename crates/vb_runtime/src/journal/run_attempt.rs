/// Gives a durable row the run attempt that wrote it. Suspension and slot rows
/// carry the attempt on disk but not in the runtime event they come from.
fn with_run_attempt(mut event: JournalEvent, current: NonZeroU16) -> JournalEvent {
    if let JournalEvent::WaitScheduledEvent { attempt, .. }
    | JournalEvent::WaitResolvedEvent { attempt, .. }
    | JournalEvent::AskScheduledEvent { attempt, .. }
    | JournalEvent::AskAnsweredEvent { attempt, .. }
    | JournalEvent::AskTimedOutEvent { attempt, .. }
    | JournalEvent::SuspensionDeadlineEvent { attempt, .. }
    | JournalEvent::SlotWrittenEvent { attempt, .. } = &mut event
    {
        *attempt = current.get();
    }
    event
}

impl StorageRuntimeJournal {
    fn attempt_storage_events(
        events: &[RuntimeJournalEvent],
        start_seq: EventSeq,
        attempt: NonZeroU16,
    ) -> RuntimeResult<Vec<JournalEvent>> {
        let mut storage_events = Vec::new();
        storage_events
            .try_reserve(events.len())
            .map_err(|_| RuntimeError::from(vb_storage::JournalError::QueueFull))?;
        for (offset, event) in events.iter().enumerate() {
            let seq = Self::sequence_at_offset(start_seq, offset)?;
            let event = Self::storage_event(event.clone(), seq)?;
            storage_events.push(with_run_attempt(event, attempt));
        }
        Ok(storage_events)
    }
}
