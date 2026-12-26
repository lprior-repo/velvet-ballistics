/// The record headers and the RunFailed row that share the batch of a denial.
const GATE_DECISION_BATCH_ROOM: u64 = 4_096;

type GateFailureAppend<R> = fn(
    &dyn crate::journal::RuntimeJournal,
    R,
    vb_storage::EventSeq,
    u16,
) -> crate::RuntimeResult<()>;

impl Shard {
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn append_gate_decision_strict(
        &mut self,
        record: vb_core::manual_gate::GateOutcomeRecord,
    ) -> crate::RuntimeResult<()> {
        let run = record.run;
        let gate = record.gate;

        if !record.is_structurally_valid() {
            return Err(crate::RuntimeError::InvalidGateDecisionRecord);
        }

        let seq = self.journal_sequence_for(run);
        let next = Self::checked_next_seq(seq)?;

        self.reserve_journal_sequence_slot(run)?;

        let event_bytes = Self::gate_decision_event_bytes(&record, seq)?;
        Self::check_gate_decision_size(gate, event_bytes)?;
        let projected = self
            .run_state_get(run)
            .map(|state| state.journal_bytes_written)
            .ok_or(crate::RuntimeError::RunNotFound)?
            .checked_add(event_bytes)
            .ok_or(crate::RuntimeError::EncodeFailed)?;
        let state = self
            .run_state_get(run)
            .ok_or(crate::RuntimeError::RunNotFound)?;
        if Self::journal_bytes_exceeds_budget(state, projected) {
            return Err(crate::RuntimeError::GateJournalBudgetExceeded { gate });
        }

        self.journal.append_gate_decision_strict(record, seq)?;

        let _previous = self.journal_sequences.insert(run, next);

        let state = self
            .run_state_get_mut(run)
            .ok_or(crate::RuntimeError::RunNotFound)?;
        state.journal_bytes_written = projected;

        Ok(())
    }

    pub(crate) fn append_legacy_gate_failure_strict(
        &mut self,
        record: vb_core::manual_gate::GateOutcomeRecord,
    ) -> crate::RuntimeResult<Option<u64>> {
        if !record.is_structurally_valid() {
            return Err(crate::RuntimeError::InvalidGateDecisionRecord);
        }
        self.append_gate_failure_pair(
            record.run,
            record.gate,
            record,
            Self::gate_decision_event_bytes,
            |journal, record, seq, attempt| {
                journal.append_gate_decision_failing_run_strict(record, seq, attempt)
            },
        )
    }

    /// Refuses a decision the journal cannot hold, before anything is written.
    pub(crate) fn check_gate_decision_size(
        gate: vb_core::manual_gate::GateId,
        bytes: u64,
    ) -> crate::RuntimeResult<()> {
        let max = u64::from(vb_storage::MAX_JOURNAL_EVENT_PAYLOAD_BYTES)
            .saturating_sub(GATE_DECISION_BATCH_ROOM);
        if bytes > max {
            return Err(crate::RuntimeError::GateEvaluationFailed {
                source: crate::manual_gate::GateError::DecisionTooLarge {
                    gate: gate.get(),
                    bytes,
                    max,
                },
            });
        }
        Ok(())
    }

    fn append_gate_failure_pair<R>(
        &mut self,
        run: vb_core::ids::RunId,
        gate: vb_core::manual_gate::GateId,
        record: R,
        decision_bytes: impl FnOnce(&R, vb_storage::EventSeq) -> crate::RuntimeResult<u64>,
        append: GateFailureAppend<R>,
    ) -> crate::RuntimeResult<Option<u64>> {
        let seq = self.journal_sequence_for(run);
        let run_failed_seq = Self::checked_next_seq(seq)?;
        let next = Self::checked_next_seq(run_failed_seq)?;
        self.reserve_journal_sequence_slot(run)?;
        let bytes = decision_bytes(&record, seq)?;
        Self::check_gate_decision_size(gate, bytes)?;
        let Some((projected, attempt)) =
            self.project_gate_failure(run, gate, run_failed_seq, bytes)?
        else {
            return Ok(None);
        };
        append(self.journal.as_ref(), record, seq, attempt)?;
        let _previous = self.journal_sequences.insert(run, next);
        Ok(Some(projected))
    }

    fn project_gate_failure(
        &self,
        run: vb_core::ids::RunId,
        gate: vb_core::manual_gate::GateId,
        run_failed_seq: vb_storage::EventSeq,
        decision_bytes: u64,
    ) -> crate::RuntimeResult<Option<(u64, u16)>> {
        let state = self
            .run_state_get(run)
            .ok_or(crate::RuntimeError::RunNotFound)?;
        let attempt = state.run_attempt.get();
        let run_failed = crate::journal::RuntimeJournalEvent::RunFailed { run, attempt };
        let failed_bytes = crate::journal::charged_batch_bytes(
            self.journal.as_ref(),
            core::slice::from_ref(&run_failed),
            run_failed_seq,
        )?;
        let projected = state
            .journal_bytes_written
            .checked_add(decision_bytes)
            .and_then(|bytes| bytes.checked_add(failed_bytes))
            .ok_or(crate::RuntimeError::GateJournalBudgetExceeded { gate })?;
        Ok((!Self::journal_bytes_exceeds_budget(state, projected)).then_some((projected, attempt)))
    }

    #[cfg_attr(not(test), allow(dead_code))]
    #[cold]
    fn gate_decision_event_bytes(
        record: &vb_core::manual_gate::GateOutcomeRecord,
        seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<u64> {
        let event = vb_storage::JournalEvent::GateDecisionEvent {
            run: record.run,
            seq,
            record: Box::new(record.clone()),
        };
        let encoded =
            postcard::to_allocvec(&event).map_err(|_| crate::RuntimeError::EncodeFailed)?;
        u64::try_from(encoded.len()).map_err(|_| crate::RuntimeError::EncodeFailed)
    }
}
