impl Shard {
    pub(crate) fn append_gate_opened_bound_strict(
        &mut self,
        gate: vb_core::manual_gate::BoundManualGate,
        opened_at_ms: u64,
        requester: vb_core::manual_gate::ApproverId,
    ) -> crate::RuntimeResult<vb_storage::EventSeq> {
        let run = gate.gate.run;
        if !gate.is_structurally_valid() || !requester.is_valid() {
            return Err(crate::RuntimeError::InvalidGateOpenedRecord);
        }
        self.append_gate_opened_bound_record(gate, opened_at_ms, requester, run)
    }

    fn append_gate_opened_bound_record(
        &mut self,
        gate: vb_core::manual_gate::BoundManualGate,
        opened_at_ms: u64,
        requester: vb_core::manual_gate::ApproverId,
        run: vb_core::ids::RunId,
    ) -> crate::RuntimeResult<vb_storage::EventSeq> {
        let seq = self.journal_sequence_for(run);
        let next = Self::checked_next_seq(seq)?;
        self.reserve_journal_sequence_slot(run)?;
        let event_bytes =
            Self::gate_opened_bound_event_bytes(&gate, opened_at_ms, &requester, seq)?;
        let projected = self.projected_bound_gate_bytes(run, gate.gate.id, event_bytes)?;
        if self.bound_gate_journal_exceeds_budget(run, projected)? {
            return Err(crate::RuntimeError::GateJournalBudgetExceeded { gate: gate.gate.id });
        }
        self.journal
            .append_gate_opened_bound_strict(gate, opened_at_ms, requester, seq)?;
        let _previous = self.journal_sequences.insert(run, next);
        let state = self
            .run_state_get_mut(run)
            .ok_or(crate::RuntimeError::RunNotFound)?;
        state.journal_bytes_written = projected;
        Ok(seq)
    }

    fn projected_bound_gate_bytes(
        &self,
        run: vb_core::ids::RunId,
        gate: vb_core::manual_gate::GateId,
        event_bytes: u64,
    ) -> crate::RuntimeResult<u64> {
        self.run_state_get(run)
            .map(|state| state.journal_bytes_written)
            .ok_or(crate::RuntimeError::RunNotFound)?
            .checked_add(event_bytes)
            .ok_or(crate::RuntimeError::GateJournalBudgetExceeded { gate })
    }

    fn bound_gate_journal_exceeds_budget(
        &self,
        run: vb_core::ids::RunId,
        projected: u64,
    ) -> crate::RuntimeResult<bool> {
        let state = self
            .run_state_get(run)
            .ok_or(crate::RuntimeError::RunNotFound)?;
        Ok(Self::journal_bytes_exceeds_budget(state, projected))
    }

    pub(crate) fn append_gate_decision_bound_strict(
        &mut self,
        record: vb_core::manual_gate::BoundGateOutcomeRecord,
    ) -> crate::RuntimeResult<()> {
        let run = record.record.run;
        if !record.is_structurally_valid() {
            return Err(crate::RuntimeError::InvalidGateDecisionRecord);
        }
        let seq = self.journal_sequence_for(run);
        let next = Self::checked_next_seq(seq)?;
        self.reserve_journal_sequence_slot(run)?;
        let event_bytes = Self::gate_decision_bound_event_bytes(&record, seq)?;
        Self::check_gate_decision_size(record.record.gate, event_bytes)?;
        let projected = self.projected_bound_gate_bytes(run, record.record.gate, event_bytes)?;
        if self.bound_gate_journal_exceeds_budget(run, projected)? {
            return Err(crate::RuntimeError::GateJournalBudgetExceeded {
                gate: record.record.gate,
            });
        }
        self.journal
            .append_gate_decision_bound_strict(record, seq)?;
        let _previous = self.journal_sequences.insert(run, next);
        let state = self
            .run_state_get_mut(run)
            .ok_or(crate::RuntimeError::RunNotFound)?;
        state.journal_bytes_written = projected;
        Ok(())
    }

    pub(crate) fn append_bound_gate_failure_strict(
        &mut self,
        record: vb_core::manual_gate::BoundGateOutcomeRecord,
    ) -> crate::RuntimeResult<Option<u64>> {
        if !record.is_structurally_valid() {
            return Err(crate::RuntimeError::InvalidGateDecisionRecord);
        }
        self.append_gate_failure_pair(
            record.record.run,
            record.record.gate,
            record,
            Self::gate_decision_bound_event_bytes,
            |journal, record, seq, attempt| {
                let run_failed = crate::journal::RuntimeJournalEvent::RunFailed {
                    run: record.record.run,
                    attempt,
                };
                journal.append_gate_decision_bound_failing_run_strict(record, seq, run_failed)
            },
        )
    }

    fn gate_opened_bound_event_bytes(
        gate: &vb_core::manual_gate::BoundManualGate,
        opened_at_ms: u64,
        requester: &vb_core::manual_gate::ApproverId,
        seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<u64> {
        let event = vb_storage::JournalEvent::GateOpenedBoundEvent {
            run: gate.gate.run,
            seq,
            gate: gate.clone(),
            opened_at_ms,
            requester: requester.clone(),
        };
        let encoded =
            postcard::to_allocvec(&event).map_err(|_| crate::RuntimeError::EncodeFailed)?;
        u64::try_from(encoded.len()).map_err(|_| crate::RuntimeError::EncodeFailed)
    }

    #[cold]
    pub(crate) fn gate_decision_bound_event_bytes(
        record: &vb_core::manual_gate::BoundGateOutcomeRecord,
        seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<u64> {
        let event = vb_storage::JournalEvent::GateDecisionBoundEvent {
            run: record.record.run,
            seq,
            record: Box::new(record.clone()),
        };
        let encoded =
            postcard::to_allocvec(&event).map_err(|_| crate::RuntimeError::EncodeFailed)?;
        u64::try_from(encoded.len()).map_err(|_| crate::RuntimeError::EncodeFailed)
    }
}
