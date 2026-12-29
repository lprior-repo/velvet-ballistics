#[cfg(all(test, not(kani)))]
std::thread_local! {
    pub(crate) static SCHEDULE_OFFER: std::cell::Cell<Option<(RunId, Option<vb_core::ActionTicket>, usize)>> =
        const { std::cell::Cell::new(None) };
}

#[cfg(all(test, not(kani)))]
fn observe_schedule_offer(
    run: RunId,
    events: &[RuntimeJournalEvent],
    snapshot: impl FnOnce() -> (Option<vb_core::ActionTicket>, usize),
) {
    if matches!(
        events.last(),
        Some(RuntimeJournalEvent::ActionScheduledTicket { .. })
    ) {
        let (pending, queued) = snapshot();
        SCHEDULE_OFFER.set(Some((run, pending, queued)));
    }
}

impl Shard {
    #[cfg(not(kani))]
    pub(crate) fn append_journal_event(&mut self, event: RuntimeJournalEvent) -> RuntimeResult<()> {
        let run = event.run_id();
        let seq = self.journal_sequence_for(run);
        let next = Self::journal_sequence_after(seq, 1)?;
        self.reserve_journal_sequence_slot(run)?;
        match self.journal_attempts.get(&run) {
            Some(attempt) => self.journal.append_attempt_batch(&[event], seq, *attempt)?,
            None => self.journal.append_sequenced(event, seq)?,
        }
        let _previous = self.journal_sequences.insert(run, next);
        Ok(())
    }

    #[cfg(not(kani))]
    pub(crate) fn append_journal_event_batch(
        &mut self,
        events: &[RuntimeJournalEvent],
    ) -> RuntimeResult<()> {
        let Some((first, rest)) = events.split_first() else {
            return Ok(());
        };
        let run = first.run_id();
        for event in rest {
            if event.run_id() != run {
                return Err(RuntimeError::UnsupportedOperation {
                    operation: "mixed_run_journal_batch",
                });
            }
        }
        let seq = self.journal_sequence_for(run);
        let next = Self::journal_sequence_after(seq, events.len())?;
        self.reserve_journal_sequence_slot(run)?;
        #[cfg(test)]
        observe_schedule_offer(run, events, || {
            (self.pending_action_get(run), self.command_queue_len())
        });
        match self.journal_attempts.get(&run) {
            Some(attempt) => self.journal.append_attempt_batch(events, seq, *attempt)?,
            None => self.journal.append_sequenced_batch(events, seq)?,
        }
        let _previous = self.journal_sequences.insert(run, next);
        Ok(())
    }

    #[cfg(not(kani))]
    pub(crate) fn append_admission_journal_event_batch(
        &mut self,
        events: &[RuntimeJournalEvent],
        inputs: vb_storage::RunInputsRecord,
    ) -> RuntimeResult<()> {
        let Some(first) = events.first() else {
            return Err(RuntimeError::UnsupportedOperation {
                operation: "empty_admission_journal_batch",
            });
        };
        let run = first.run_id();
        if run != inputs.run() || events.iter().any(|event| event.run_id() != run) {
            return Err(RuntimeError::UnsupportedOperation {
                operation: "mixed_run_journal_batch",
            });
        }
        let seq = self.journal_sequence_for(run);
        let next = Self::journal_sequence_after(seq, events.len())?;
        self.reserve_journal_sequence_slot(run)?;
        self.journal.append_admission_batch(events, seq, inputs)?;
        let _previous = self.journal_sequences.insert(run, next);
        Ok(())
    }

    #[cfg(not(kani))]
    pub(crate) fn append_journal_events_atomically<const N: usize>(
        &mut self,
        events: [RuntimeJournalEvent; N],
    ) -> RuntimeResult<()> {
        self.append_journal_event_batch(&events)
    }

    #[cfg(kani)]
    pub(crate) fn append_journal_event(
        &mut self,
        _event: RuntimeJournalEvent,
    ) -> RuntimeResult<()> {
        Ok(())
    }

    #[cfg(kani)]
    pub(crate) fn append_journal_event_batch(
        &mut self,
        _events: &[RuntimeJournalEvent],
    ) -> RuntimeResult<()> {
        Ok(())
    }

    #[cfg(kani)]
    pub(crate) fn append_admission_journal_event_batch(
        &mut self,
        _events: &[RuntimeJournalEvent],
        _inputs: vb_storage::RunInputsRecord,
    ) -> RuntimeResult<()> {
        Ok(())
    }

    #[cfg(kani)]
    pub(crate) fn append_journal_events_atomically<const N: usize>(
        &mut self,
        _events: [RuntimeJournalEvent; N],
    ) -> RuntimeResult<()> {
        Ok(())
    }
}
