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

        let projected = self.project_policy_decision_bytes(&decision, seq)?;
        self.journal.append_policy_decision_strict(decision, seq)?;

        let _previous = self.journal_sequences.insert(run, next);

        let state = self
            .run_state_get_mut(run)
            .ok_or(crate::RuntimeError::RunNotFound)?;
        state.journal_bytes_written = projected;

        Ok(())
    }

    fn project_policy_decision_bytes(
        &self,
        decision: &vb_core::policy::DecisionRecord,
        seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<u64> {
        let event_bytes = Self::policy_decision_event_bytes(decision, seq)?;
        let state = self
            .run_state_get(decision.ticket.run)
            .ok_or(crate::RuntimeError::RunNotFound)?;
        let projected = state
            .journal_bytes_written
            .checked_add(event_bytes)
            .ok_or(crate::RuntimeError::EncodeFailed)?;
        if Self::journal_bytes_exceeds_budget(state, projected) {
            return Err(crate::RuntimeError::ResourceQuotaExceeded {
                resource: "max_journal_bytes_total",
                requested: projected,
                available: state
                    .admission
                    .as_ref()
                    .and_then(|a| a.budget())
                    .map_or(u64::MAX, |b| b.max_journal_bytes_total),
            });
        }
        Ok(projected)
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
