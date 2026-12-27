const CALLS: [&str; 2] = ["journal_ledger::advance", "journal_ledger::over_budget"];

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_005_drive_apply/journal_bytes.rs"]
mod journal_bytes {
impl Shard {
    pub(crate) fn journal_bytes_after_append(
        &self,
        state: &RunState,
        events: &[RuntimeJournalEvent],
    ) -> RuntimeResult<u64> {
        let bytes = self.journal_batch_bytes(events)?;
        crate::shard::journal_ledger::advance(state.journal_bytes_written, bytes)
            .ok_or(RuntimeError::EncodeFailed)
    }

    pub(crate) fn journal_bytes_exceeds_budget(state: &RunState, projected: u64) -> bool {
        let budget = state.admission.as_ref().and_then(|a| a.budget());
        crate::shard::journal_ledger::over_budget(
            projected,
            budget.map(|budget| budget.max_journal_bytes_total),
        )
    }

}
}

#[path = "crates/vb_runtime/src/shard/impl_parts/gate_bound.rs"]
mod gate_bound {
impl Shard {
    fn projected_bound_gate_bytes(
        &self,
        run: vb_core::ids::RunId,
        gate: vb_core::manual_gate::GateId,
        event_bytes: u64,
    ) -> crate::RuntimeResult<u64> {
        let written = self
            .run_state_get(run)
            .map(|state| state.journal_bytes_written)
            .ok_or(crate::RuntimeError::RunNotFound)?;
        crate::shard::journal_ledger::advance(written, event_bytes)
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

}
}

#[path = "crates/vb_runtime/src/shard/impl_parts/chunk_001/journal_sequences.rs"]
mod journal_sequences {
impl Shard {
    pub(crate) fn journal_sequence_after(seq: EventSeq, count: usize) -> RuntimeResult<EventSeq> {
        let count = u64::try_from(count)
            .map_err(|_| RuntimeError::from(vb_storage::JournalError::SequenceOverflow))?;
        crate::shard::journal_ledger::advance(seq.get(), count)
            .map(EventSeq::new)
            .ok_or_else(|| RuntimeError::from(vb_storage::JournalError::SequenceOverflow))
    }

}
}

#[path = "crates/vb_runtime/src/shard/impl_parts/policy_decision.rs"]
mod policy_decision {
impl Shard {
    fn checked_next_seq(seq: vb_storage::EventSeq) -> crate::RuntimeResult<vb_storage::EventSeq> {
        crate::shard::journal_ledger::advance(seq.get(), 1)
            .map(vb_storage::EventSeq::new)
            .ok_or_else(|| crate::RuntimeError::from(vb_storage::JournalError::SequenceOverflow))
    }

}
}
