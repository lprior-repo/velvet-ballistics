use vb_core::manual_gate::{
    ApproverId, BoundGateOutcomeRecord, BoundManualGate, GateDecision, GateDecisionInput, GateId,
    GateOutcomeRecord, ManualGate, OperatorTrust,
};

use crate::manual_gate::{
    evaluate_bound_decision, evaluate_bound_timeout, evaluate_decision, evaluate_timeout,
};
use crate::shard::types::{BoundOpenGate, OpenGate};

impl Shard {
    pub(crate) fn open_gate(
        &mut self,
        gate: ManualGate,
        opened_at_ms: u64,
        requester: ApproverId,
    ) -> RuntimeResult<()> {
        let run = gate.run;
        if !self.run_state_contains(run) {
            return Err(RuntimeError::RunNotFound);
        }
        if self.open_gates.contains_key(&gate.id) || self.bound_open_gates.contains_key(&gate.id) {
            return Err(RuntimeError::GateAlreadyOpen { gate: gate.id });
        }
        self.check_gate_suspendable(run)?;
        self.reserve_open_gate_slot()?;
        self.append_gate_opened_strict(gate.clone(), opened_at_ms, requester.clone())?;
        self.apply(run, RuntimeEvent::AwaitAction)?;
        let open = OpenGate {
            gate,
            opened_at_ms,
            requester,
            delegated_to: None,
        };
        self.open_gates.insert(open.gate.id, open);
        Ok(())
    }

    pub(crate) fn submit_gate_decision(
        &mut self,
        run: RunId,
        input: GateDecisionInput,
    ) -> RuntimeResult<GateOutcomeRecord> {
        let clock_ms = crate::shard::helpers::submission_time()?;
        Self::check_timestamp_not_future(input.decided_at_ms, clock_ms)?;
        let open = self.open_legacy_gate_for(run, input.gate)?;
        crate::manual_gate::check_live_processing_window(
            &open.gate,
            open.opened_at_ms,
            clock_ms,
        )
        .map_err(|source| RuntimeError::GateEvaluationFailed { source })?;
        Self::check_gate_delegate(open.delegated_to.as_ref(), input.gate, &input.approver)?;
        let record = evaluate_decision(&open.gate, open.opened_at_ms, &open.requester, &input)
            .map_err(|source| RuntimeError::GateEvaluationFailed { source })?;
        if matches!(input.decision, GateDecision::Deny) {
            self.fail_legacy_gate_run(&record)?;
        } else {
            self.append_gate_decision_strict(record.clone())?;
            self.apply_gate_decision_effects(run, input.gate, input.decision, &record)?;
        }
        Ok(record)
    }

    fn apply_gate_decision_effects(
        &mut self,
        run: RunId,
        gate: GateId,
        decision: GateDecision,
        record: &GateOutcomeRecord,
    ) -> RuntimeResult<()> {
        match decision {
            GateDecision::Approve | GateDecision::BreakGlass => {
                self.open_gates.swap_remove(&gate);
                self.resume_when_no_gate_is_open(run)?;
            }
            GateDecision::Deny => {
                return Err(RuntimeError::UnsupportedOperation {
                    operation: "legacy_deny_requires_atomic_failure",
                });
            }
            GateDecision::RequestMoreEvidence => {}
            GateDecision::Delegate => {
                let delegated_to = record.delegated_to.clone();
                if let Some(open) = self.open_gates.get_mut(&gate) {
                    open.delegated_to = delegated_to;
                }
            }
        }
        Ok(())
    }

    /// An approval settles its own gate. The run resumes with its last open gate.
    fn resume_when_no_gate_is_open(&mut self, run: RunId) -> RuntimeResult<()> {
        if self.open_gate_for(run).is_some() {
            return Ok(());
        }
        self.handle_resume(run)
            .map(|_receipt| ())
            .map_err(RuntimeError::from)
    }

    pub(crate) fn escalate_timed_out_gate(
        &mut self,
        run: RunId,
        gate: GateId,
        now_ms: u64,
    ) -> RuntimeResult<GateOutcomeRecord> {
        let open = self.open_legacy_gate_for(run, gate)?;
        let record = evaluate_timeout(&open.gate, &open.requester, open.opened_at_ms, now_ms)
            .map_err(|source| RuntimeError::GateEvaluationFailed { source })?;
        self.fail_legacy_gate_run(&record)?;
        Ok(record)
    }

    fn open_legacy_gate_for(&mut self, run: RunId, gate: GateId) -> RuntimeResult<OpenGate> {
        if self.bound_open_gates.contains_key(&gate) {
            return Err(RuntimeError::GateEvaluationFailed {
                source: crate::manual_gate::GateError::BoundGateRequired { gate: gate.get() },
            });
        }
        let open = self
            .open_gates
            .get(&gate)
            .ok_or(RuntimeError::GateNotOpen { gate })?
            .clone();
        Self::check_gate_run(&open.gate, run)?;
        self.ensure_gate_run_state(run, gate)?;
        Ok(open)
    }

    fn ensure_gate_run_state(&mut self, run: RunId, gate: GateId) -> RuntimeResult<()> {
        if !self.run_state_contains(run) {
            self.open_gates.swap_remove(&gate);
            return Err(RuntimeError::RunNotFound);
        }
        Ok(())
    }

    fn check_gate_delegate(
        delegated_to: Option<&vb_core::manual_gate::ApproverId>,
        gate: GateId,
        approver: &vb_core::manual_gate::ApproverId,
    ) -> RuntimeResult<()> {
        if let Some(delegate) = delegated_to
            && approver != delegate
        {
            return Err(RuntimeError::GateWrongDelegate {
                gate,
                expected: delegate.clone(),
                actual: approver.clone(),
            });
        }
        Ok(())
    }

    fn check_gate_run(gate: &ManualGate, run: RunId) -> RuntimeResult<()> {
        if gate.run != run {
            return Err(RuntimeError::GateRunMismatch {
                gate: gate.id,
                expected: gate.run,
                actual: run,
            });
        }
        Ok(())
    }

    pub(crate) fn validate_open_gate_decision(
        &self,
        run: RunId,
        input: &GateDecisionInput,
    ) -> RuntimeResult<()> {
        match self.open_gates.get(&input.gate) {
            Some(open) => Self::check_gate_run(&open.gate, run),
            None => Err(RuntimeError::GateNotOpen { gate: input.gate }),
        }
    }

    fn check_gate_suspendable(&self, run: RunId) -> RuntimeResult<()> {
        let state = self.get_runtime_state_or_running(run);
        if !matches!(state, RuntimeState::Initial | RuntimeState::Running) {
            return Err(RuntimeError::GateRunNotSuspendable { run, state });
        }
        if self.pending_action_get(run).is_some()
            || self.pending_timer_get(run).is_some()
            || self.pending_ask_authorities.contains_key(&run)
        {
            return Err(RuntimeError::GateRunNotSuspendable { run, state });
        }
        Ok(())
    }

    fn fail_legacy_gate_run(&mut self, record: &GateOutcomeRecord) -> RuntimeResult<()> {
        self.fail_gate_run(record.run, record.gate, |shard| {
            shard.append_legacy_gate_failure_strict(record.clone())
        })
    }

    fn fail_gate_run(
        &mut self,
        run: RunId,
        gate: GateId,
        append_pair: impl FnOnce(&mut Self) -> RuntimeResult<Option<u64>>,
    ) -> RuntimeResult<()> {
        self.reserve_terminal_run_slot(run)?;
        self.checked_out_run_insert(run)?;
        let (projected, budget_exceeded) = match self.commit_gate_failure(run, append_pair) {
            Ok(committed) => committed,
            Err(error) => {
                self.checked_out_run_remove(run);
                return Err(error);
            }
        };
        let Some(mut state) = self.run_state_remove(run) else {
            self.checked_out_run_remove(run);
            return Err(RuntimeError::RunNotFound);
        };
        state.journal_bytes_written = projected;
        let retry_step = state.frame.pc();
        // Terminal cleanup publishes terminal membership and retires the run's gates.
        self.fail_run_state_with_retry_checkpoint(run, retry_step, state)?;
        if budget_exceeded {
            return Err(RuntimeError::GateJournalBudgetExceeded { gate });
        }
        Ok(())
    }

    fn commit_gate_failure(
        &mut self,
        run: RunId,
        append_pair: impl FnOnce(&mut Self) -> RuntimeResult<Option<u64>>,
    ) -> RuntimeResult<(u64, bool)> {
        match append_pair(self)? {
            Some(bytes) => Ok((bytes, false)),
            // On budget exhaustion only RunFailed is journaled.
            None => self
                .append_gate_budget_failure(run)
                .map(|bytes| (bytes, true)),
        }
    }

    fn append_gate_budget_failure(&mut self, run: RunId) -> RuntimeResult<u64> {
        let state = self.run_state_get(run).ok_or(RuntimeError::RunNotFound)?;
        let fallback = [RuntimeJournalEvent::RunFailed {
            run,
            attempt: state.run_attempt.get(),
        }];
        let projected = self.journal_bytes_after_append(state, &fallback)?;
        self.append_journal_event_batch(&fallback)?;
        Ok(projected)
    }
}
