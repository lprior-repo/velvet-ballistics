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
        use crate::shard::helpers::gate_answer::{Found, find};
        let open = self.open_gates.get(&gate).cloned();
        let owner = open.as_ref().map(|open| open.gate.run);
        let found = find(
            self.bound_open_gates.contains_key(&gate),
            owner.map(RunId::get),
            run.get(),
            self.run_state_contains(run),
        );
        match (found, open) {
            (Found::Open, Some(open)) => Ok(open),
            (Found::OtherKind, _) => Err(RuntimeError::GateEvaluationFailed {
                source: crate::manual_gate::GateError::BoundGateRequired { gate: gate.get() },
            }),
            (Found::OtherRun, Some(open)) => Err(Self::gate_run_mismatch(&open.gate, run)),
            (Found::RunGone, _) => {
                self.open_gates.swap_remove(&gate);
                Err(RuntimeError::RunNotFound)
            }
            _ => Err(RuntimeError::GateNotOpen { gate }),
        }
    }

    fn check_gate_delegate(
        delegated_to: Option<&vb_core::manual_gate::ApproverId>,
        gate: GateId,
        approver: &vb_core::manual_gate::ApproverId,
    ) -> RuntimeResult<()> {
        let is_delegate = delegated_to.map(|delegate| approver == delegate);
        match delegated_to {
            Some(delegate) if !crate::shard::helpers::gate_answer::may_answer(is_delegate) => {
                Err(RuntimeError::GateWrongDelegate {
                    gate,
                    expected: delegate.clone(),
                    actual: approver.clone(),
                })
            }
            _ => Ok(()),
        }
    }

    fn gate_run_mismatch(gate: &ManualGate, run: RunId) -> RuntimeError {
        RuntimeError::GateRunMismatch {
            gate: gate.id,
            expected: gate.run,
            actual: run,
        }
    }

    pub(crate) fn validate_open_gate_decision(
        &self,
        run: RunId,
        input: &GateDecisionInput,
    ) -> RuntimeResult<()> {
        use crate::shard::helpers::gate_answer::{Found, find};
        let open = self.open_gates.get(&input.gate);
        // The queue tells the caller only what the gate says. The shard asks for the rest.
        match (
            find(
                false,
                open.map(|open| open.gate.run.get()),
                run.get(),
                true,
            ),
            open,
        ) {
            (Found::Open, _) => Ok(()),
            (Found::OtherRun, Some(open)) => Err(Self::gate_run_mismatch(&open.gate, run)),
            _ => Err(RuntimeError::GateNotOpen { gate: input.gate }),
        }
    }

    fn check_gate_suspendable(&self, run: RunId) -> RuntimeResult<()> {
        self.require_gate_may_open(run, None)
    }

    fn gate_standing(state: RuntimeState) -> crate::shard::helpers::gate_pause::Standing {
        use crate::shard::helpers::gate_pause::Standing;
        match state {
            RuntimeState::Initial | RuntimeState::Running => Standing::Ready,
            RuntimeState::Resumable => Standing::Resting,
            _ => Standing::Other,
        }
    }

    /// `bound_to` is the action that a bound gate guards.
    fn require_gate_may_open(
        &self,
        run: RunId,
        bound_to: Option<vb_core::ActionId>,
    ) -> RuntimeResult<()> {
        use crate::shard::helpers::gate_pause::{Pending, may_open};
        let state = self.get_runtime_state_or_running(run);
        let standing = Self::gate_standing(state);
        let pending = match self.pending_action_get(run) {
            None => Pending::Nothing,
            Some(ticket) if Some(ticket.action) == bound_to => Pending::ThisAction,
            Some(_) => Pending::OtherAction,
        };
        may_open(
            bound_to.is_some(),
            standing,
            pending,
            self.pending_timer_get(run).is_some(),
            self.pending_ask_authorities.contains_key(&run),
        )
        .then_some(())
        .ok_or(RuntimeError::GateRunNotSuspendable { run, state })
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
        append_failure: impl FnOnce(&mut Self) -> RuntimeResult<Option<RunState>>,
    ) -> RuntimeResult<()> {
        self.reserve_terminal_run_slot(run)?;
        self.reserve_checked_out_run_slot(run)?;
        if let Some(failed) = append_failure(self)? {
            return self.retire_failed_run(run, failed);
        }
        // On budget exhaustion the decision is refused and the run still fails.
        self.fail_command_run_on_journal_budget(run)?;
        Err(RuntimeError::GateJournalBudgetExceeded { gate })
    }
}
