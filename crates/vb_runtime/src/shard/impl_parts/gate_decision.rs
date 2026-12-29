use crate::shard::run_failure::{BudgetGate, FailurePrefix};

/// The record headers and the RunFailed row that share the batch of a denial.
const GATE_DECISION_BATCH_ROOM: u64 = 4_096;

type GateFailureAppend<R> = fn(
    &dyn crate::journal::RuntimeJournal,
    R,
    vb_storage::EventSeq,
    &[crate::journal::RuntimeJournalEvent],
) -> crate::RuntimeResult<()>;

impl Shard {
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn append_gate_decision_strict(
        &mut self,
        record: vb_core::manual_gate::GateOutcomeRecord,
    ) -> crate::RuntimeResult<()> {
        let run = record.run;

        if !record.is_structurally_valid() {
            return Err(crate::RuntimeError::InvalidGateDecisionRecord);
        }

        let seq = self.journal_sequence_for(run);
        let next = Self::checked_next_seq(seq)?;

        self.reserve_journal_sequence_slot(run)?;

        let projected = self.project_gate_decision_bytes(&record, seq)?;

        self.journal.append_gate_decision_strict(record, seq)?;

        let _previous = self.journal_sequences.insert(run, next);

        let state = self
            .run_state_get_mut(run)
            .ok_or(crate::RuntimeError::RunNotFound)?;
        state.journal_bytes_written = projected;

        Ok(())
    }

    fn project_gate_decision_bytes(
        &self,
        record: &vb_core::manual_gate::GateOutcomeRecord,
        seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<u64> {
        let run = record.run;
        let gate = record.gate;
        let event_bytes = Self::gate_decision_event_bytes(record, seq)?;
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

        Ok(projected)
    }

    pub(crate) fn append_legacy_gate_failure_strict(
        &mut self,
        record: vb_core::manual_gate::GateOutcomeRecord,
    ) -> crate::RuntimeResult<Option<crate::shard::RunState>> {
        if !record.is_structurally_valid() {
            return Err(crate::RuntimeError::InvalidGateDecisionRecord);
        }
        self.append_gate_failure(
            record.run,
            record.gate,
            record,
            Self::gate_decision_event_bytes,
            |journal, record, seq, failure| {
                journal.append_gate_decision_failing_run_strict(record, seq, failure)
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

    /// Commits the decision, RunFailed and the retry checkpoint as one strict
    /// batch. Returns `None`, with nothing written, when the budget has no room.
    fn append_gate_failure<R>(
        &mut self,
        run: vb_core::ids::RunId,
        gate: vb_core::manual_gate::GateId,
        record: R,
        decision_bytes: impl FnOnce(&R, vb_storage::EventSeq) -> crate::RuntimeResult<u64>,
        append: GateFailureAppend<R>,
    ) -> crate::RuntimeResult<Option<crate::shard::RunState>> {
        let seq = self.journal_sequence_for(run);
        self.reserve_journal_sequence_slot(run)?;
        let bytes = decision_bytes(&record, seq)?;
        Self::check_gate_decision_size(gate, bytes)?;
        let Some(plan) = self.plan_gate_failure(run, bytes)? else {
            return Ok(None);
        };
        self.commit_failure_plan(run, plan, |shard, failure| {
            let after_decision = Self::checked_next_seq(seq)?;
            let next = Self::journal_sequence_after(after_decision, failure.len())?;
            append(shard.journal.as_ref(), record, seq, failure)?;
            let _previous = shard.journal_sequences.insert(run, next);
            Ok(())
        })
        .map(Some)
    }

    fn plan_gate_failure(
        &self,
        run: vb_core::ids::RunId,
        bytes: u64,
    ) -> crate::RuntimeResult<Option<crate::shard::run_failure::FailurePlan>> {
        let before = FailurePrefix { events: 1, bytes };
        let state = self
            .run_state_get(run)
            .ok_or(crate::RuntimeError::RunNotFound)?;
        let retry_step = state.frame.pc();
        self.plan_run_failure(run, before, retry_step, state, BudgetGate::Enforced)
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
