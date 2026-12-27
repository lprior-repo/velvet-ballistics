impl Shard {
    #[cfg(any(kani, test))]
    pub(crate) fn journal_seq_get(&self, run_id: RunId) -> Option<EventSeq> {
        self.journal_sequences.get(&run_id).copied()
    }

    pub(crate) fn journal_sequence_for(&self, run: RunId) -> EventSeq {
        self.journal_sequences
            .get(&run)
            .copied()
            .unwrap_or(EventSeq::ZERO)
    }

    /// The run attempt that the next rows of this run belong to.
    pub(crate) fn journal_attempt_for(&self, run: RunId) -> NonZeroU16 {
        self.journal_attempts
            .get(&run)
            .copied()
            .unwrap_or(NonZeroU16::MIN)
    }

    /// Records the attempt a recovery installed. The first one is implied.
    pub(crate) fn publish_journal_attempt(&mut self, run: RunId, attempt: NonZeroU16) {
        if attempt == NonZeroU16::MIN {
            let _removed = self.journal_attempts.swap_remove(&run);
        } else {
            let _previous = self.journal_attempts.insert(run, attempt);
        }
    }

    pub(crate) fn can_retry(&self, run: RunId) -> RuntimeResult<()> {
        if self.journal.pending_high_water_for_run(run)?.is_none() {
            return Ok(());
        }
        self.journal.flush_run_prefix(run)?;
        if self.journal.pending_high_water_for_run(run)?.is_some() {
            return Err(RuntimeError::RetryBlockedOnUndrainedJournal { run });
        }
        Ok(())
    }

    pub(crate) fn journal_sequence_after(seq: EventSeq, count: usize) -> RuntimeResult<EventSeq> {
        let count = u64::try_from(count)
            .map_err(|_| RuntimeError::from(vb_storage::JournalError::SequenceOverflow))?;
        crate::shard::journal_ledger::advance(seq.get(), count)
            .map(EventSeq::new)
            .ok_or_else(|| RuntimeError::from(vb_storage::JournalError::SequenceOverflow))
    }

    pub(crate) fn discard_journal_sequence(&mut self, run: RunId) {
        let _removed = self.journal_sequences.swap_remove(&run);
        let _attempt = self.journal_attempts.swap_remove(&run);
    }

    pub(crate) fn seed_journal_sequence(&mut self, run: RunId, seq: EventSeq) -> RuntimeResult<()> {
        self.reserve_journal_sequence_slot(run)?;
        let _previous = self.journal_sequences.insert(run, seq);
        let _attempt = self.journal_attempts.swap_remove(&run);
        Ok(())
    }
}
