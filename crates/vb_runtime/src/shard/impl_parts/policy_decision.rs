impl Shard {
    pub(crate) fn append_policy_decision_strict(
        &mut self,
        decision: vb_core::policy::DecisionRecord,
    ) -> crate::RuntimeResult<()> {
        let run = decision.ticket.run;

        self.require_pending_action_ownership(decision.ticket)?;

        let seq = self.journal_sequence_for(run);
        let next = Self::checked_next_seq(seq)?;

        self.reserve_journal_sequence_slot(run)?;

        let event_bytes = Self::policy_decision_event_bytes(&decision, seq)?;
        let projected = self
            .run_state_get(run)
            .map(|state| state.journal_bytes_written)
            .ok_or(crate::RuntimeError::RunNotFound)?
            .checked_add(event_bytes)
            .ok_or(crate::RuntimeError::EncodeFailed)?;

        self.journal.append_policy_decision_strict(decision, seq)?;

        let _previous = self.journal_sequences.insert(run, next);

        let state = self
            .run_state_get_mut(run)
            .ok_or(crate::RuntimeError::RunNotFound)?;
        state.journal_bytes_written = projected;

        Ok(())
    }

    fn policy_decision_event_bytes(
        decision: &vb_core::policy::DecisionRecord,
        seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<u64> {
        let event = vb_storage::JournalEvent::PolicyDecisionEvent {
            run: decision.ticket.run,
            seq,
            decision: decision.clone(),
        };
        let encoded =
            postcard::to_allocvec(&event).map_err(|_| crate::RuntimeError::EncodeFailed)?;
        u64::try_from(encoded.len()).map_err(|_| crate::RuntimeError::EncodeFailed)
    }

    fn checked_next_seq(seq: vb_storage::EventSeq) -> crate::RuntimeResult<vb_storage::EventSeq> {
        crate::shard::journal_ledger::advance(seq.get(), 1)
            .map(vb_storage::EventSeq::new)
            .ok_or_else(|| crate::RuntimeError::from(vb_storage::JournalError::SequenceOverflow))
    }
}
