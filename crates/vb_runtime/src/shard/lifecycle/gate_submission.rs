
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
        if self.bound_open_gates.contains_key(&input.gate) {
            return Err(RuntimeError::GateEvaluationFailed {
                source: crate::manual_gate::GateError::BoundGateRequired {
                    gate: input.gate.get(),
                },
            });
        }
        let open = self
            .open_gates
            .get(&input.gate)
            .ok_or(RuntimeError::GateNotOpen { gate: input.gate })?
            .clone();
        Self::check_gate_run(&open.gate, run)?;
        let run = open.gate.run;
        self.ensure_gate_run_state(run, input.gate)?;
        Self::check_gate_delegate(open.delegated_to.as_ref(), input.gate, &input.approver)?;
        let record = evaluate_decision(&open.gate, open.opened_at_ms, &open.requester, &input)
            .map_err(|source| RuntimeError::GateEvaluationFailed { source })?;
        self.append_gate_decision_strict(record.clone())?;
        self.apply_gate_decision_effects(run, input.gate, input.decision, &record)?;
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
                self.handle_resume(run).map_err(RuntimeError::from)?;
            }
            GateDecision::Deny => {
                self.open_gates.swap_remove(&gate);
                self.fail_gated_run(run)?;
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

    pub(crate) fn escalate_timed_out_gate(
        &mut self,
        run: RunId,
        gate: GateId,
        now_ms: u64,
    ) -> RuntimeResult<GateOutcomeRecord> {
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
        let run = open.gate.run;
        self.ensure_gate_run_state(run, gate)?;
        let record = evaluate_timeout(&open.gate, &open.requester, open.opened_at_ms, now_ms)
            .map_err(|source| RuntimeError::GateEvaluationFailed { source })?;
        self.append_gate_decision_strict(record.clone())?;
        self.open_gates.swap_remove(&gate);
        self.fail_gated_run(run)?;
        Ok(record)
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

    fn fail_gated_run(&mut self, run: RunId) -> RuntimeResult<()> {
        let state = self.take_run_state(run)?;
        match self.fail_run_state(run, state) {
            Ok(TransitionOutcome::Applied) => {}
            Ok(TransitionOutcome::JournalBudgetExceeded(state)) => {
                return self
                    .fail_run_on_journal_budget(run, *state, Vec::new())
                    .map_err(|failure| match failure {
                        DriveApplyFailure::BeforeCommit(error)
                        | DriveApplyFailure::AfterCommit(error) => error,
                    });
            }
            Err(error) => return Err(error),
        }
        self.apply(run, RuntimeEvent::Fail)
    }
}
