impl Shard {
    pub(crate) fn append_gate_opened_strict(
        &mut self,
        gate: vb_core::manual_gate::ManualGate,
        opened_at_ms: u64,
        requester: vb_core::manual_gate::ApproverId,
    ) -> crate::RuntimeResult<()> {
        let run = gate.run;
        if !gate.is_structurally_valid() || !requester.is_valid() {
            return Err(crate::RuntimeError::InvalidGateOpenedRecord);
        }
        self.append_gate_opened_record(gate, opened_at_ms, requester, run)
    }

    fn append_gate_opened_record(
        &mut self,
        gate: vb_core::manual_gate::ManualGate,
        opened_at_ms: u64,
        requester: vb_core::manual_gate::ApproverId,
        run: vb_core::ids::RunId,
    ) -> crate::RuntimeResult<()> {
        let seq = self.journal_sequence_for(run);
        let next = Self::checked_next_seq(seq)?;
        self.reserve_journal_sequence_slot(run)?;
        let event_bytes = Self::gate_opened_event_bytes(&gate, opened_at_ms, &requester, seq)?;
        let projected = self.projected_gate_opened_bytes(run, gate.id, event_bytes)?;
        self.journal
            .append_gate_opened_strict(gate, opened_at_ms, requester, seq)?;
        let _previous = self.journal_sequences.insert(run, next);
        let state = self
            .run_state_get_mut(run)
            .ok_or(crate::RuntimeError::RunNotFound)?;
        state.journal_bytes_written = projected;
        Ok(())
    }

    fn projected_gate_opened_bytes(
        &self,
        run: vb_core::ids::RunId,
        gate: vb_core::manual_gate::GateId,
        event_bytes: u64,
    ) -> crate::RuntimeResult<u64> {
        let state = self
            .run_state_get(run)
            .ok_or(crate::RuntimeError::RunNotFound)?;
        let projected = state
            .journal_bytes_written
            .checked_add(event_bytes)
            .ok_or(crate::RuntimeError::EncodeFailed)?;
        if Self::journal_bytes_exceeds_budget(state, projected) {
            return Err(crate::RuntimeError::GateJournalBudgetExceeded { gate });
        }
        Ok(projected)
    }

    fn gate_opened_event_bytes(
        gate: &vb_core::manual_gate::ManualGate,
        opened_at_ms: u64,
        requester: &vb_core::manual_gate::ApproverId,
        seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<u64> {
        let event = vb_storage::JournalEvent::GateOpenedEvent {
            run: gate.run,
            seq,
            gate: gate.clone(),
            opened_at_ms,
            requester: requester.clone(),
        };
        let encoded =
            postcard::to_allocvec(&event).map_err(|_| crate::RuntimeError::EncodeFailed)?;
        u64::try_from(encoded.len()).map_err(|_| crate::RuntimeError::EncodeFailed)
    }
}
