const CALLS: [&str; 3] = ["gate_answer::find", "gate_answer::from_future", "gate_answer::may_answer"];

#[path = "crates/vb_runtime/src/shard/lifecycle/gate_submission.rs"]
mod gate_submission {
impl Shard {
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
}
}

#[path = "crates/vb_runtime/src/shard/lifecycle/gate_submission_bound/decision.rs"]
mod decision {
impl Shard {
    pub(crate) fn submit_bound_gate_decision(
        &mut self,
        run: RunId,
        input: GateDecisionInput,
        operator_trust: OperatorTrust,
    ) -> RuntimeResult<BoundGateOutcomeRecord> {
        let clock_ms = crate::shard::helpers::submission_time()?;
        Self::check_timestamp_not_future(input.decided_at_ms, clock_ms)?;
        let open = self.open_bound_gate_for_decision(run, input.gate)?;
        Self::check_processing_deadline(&open, clock_ms)?;
        self.check_bound_gate_submitter(run, &input, &open.gate, open.delegated_to.as_ref())?;
        let record = Self::evaluate_bound_gate_decision(&open, operator_trust, &input)?;
        Self::verify_bound_gate_authority(&record, &open.gate, open.opening_seq)?;
        let decision = input.decision;
        if matches!(decision, GateDecision::Deny) {
            self.fail_bound_gate_run(run, input.gate, record.clone())?;
            return Ok(record);
        }
        self.append_gate_decision_bound_strict(record.clone())?;
        self.apply_bound_gate_decision_effects(run, input.gate, decision, &record)?;
        Ok(record)
    }

    fn open_bound_gate_for_decision(
        &mut self,
        run: RunId,
        gate: GateId,
    ) -> RuntimeResult<crate::shard::types::BoundOpenGate> {
        use crate::shard::helpers::gate_answer::{Found, find};
        let open = self.bound_open_gates.get(&gate).cloned();
        let owner = open.as_ref().map(|open| open.gate.gate.run);
        let found = find(
            self.open_gates.contains_key(&gate),
            owner.map(RunId::get),
            run.get(),
            self.run_state_contains(run),
        );
        match (found, open) {
            (Found::Open, Some(open)) => Ok(open),
            (Found::OtherKind, _) => Err(Self::legacy_gate_without_binding(gate)),
            (Found::OtherRun, Some(open)) => Err(Self::gate_run_mismatch(&open.gate.gate, run)),
            (Found::RunGone, _) => {
                self.bound_open_gates.shift_remove(&gate);
                Err(RuntimeError::RunNotFound)
            }
            _ => Err(RuntimeError::GateNotOpen { gate }),
        }
    }

    fn check_bound_gate_submitter(
        &self,
        run: RunId,
        input: &GateDecisionInput,
        gate: &BoundManualGate,
        delegated_to: Option<&ApproverId>,
    ) -> RuntimeResult<()> {
        let state = self.run_state_get(run).ok_or(RuntimeError::RunNotFound)?;
        Self::check_bound_binding(state, gate)?;
        Self::check_gate_delegate(delegated_to, input.gate, &input.approver)
    }

    pub(crate) fn validate_open_bound_gate_decision(
        &self,
        run: RunId,
        input: &GateDecisionInput,
    ) -> RuntimeResult<()> {
        Self::check_not_future(input.decided_at_ms)?;
        use crate::shard::helpers::gate_answer::{Found, find};
        let open = self.bound_open_gates.get(&input.gate);
        let found = find(
            self.open_gates.contains_key(&input.gate),
            open.map(|open| open.gate.gate.run.get()),
            run.get(),
            true,
        );
        match (found, open) {
            (Found::OtherKind, _) => Err(Self::legacy_gate_without_binding(input.gate)),
            (found, Some(open)) => {
                Self::check_processing_deadline(open, crate::shard::helpers::submission_time()?)?;
                if found != Found::Open {
                    return Err(Self::gate_run_mismatch(&open.gate.gate, run));
                }
                let state = self.run_state_get(run).ok_or(RuntimeError::RunNotFound)?;
                Self::check_bound_binding(state, &open.gate)
            }
            _ => Err(RuntimeError::GateNotOpen { gate: input.gate }),
        }
    }

    pub(crate) fn check_timestamp_not_future(
        timestamp_ms: u64,
        clock_ms: u64,
    ) -> RuntimeResult<()> {
        if crate::shard::helpers::gate_answer::from_future(timestamp_ms, clock_ms) {
            return Err(RuntimeError::GateEvaluationFailed {
                source: crate::manual_gate::GateError::TimestampFromFuture {
                    timestamp_ms,
                    clock_ms,
                },
            });
        }
        Ok(())
    }
}
}
