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

    fn evaluate_bound_gate_decision(
        open: &crate::shard::types::BoundOpenGate,
        operator_trust: OperatorTrust,
        input: &GateDecisionInput,
    ) -> RuntimeResult<BoundGateOutcomeRecord> {
        evaluate_bound_decision(
            &open.gate,
            open.opened_at_ms,
            open.opening_seq,
            &open.requester,
            operator_trust,
            input,
        )
        .map_err(|source| RuntimeError::GateEvaluationFailed { source })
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

    fn apply_bound_gate_decision_effects(
        &mut self,
        run: RunId,
        gate: GateId,
        decision: GateDecision,
        record: &BoundGateOutcomeRecord,
    ) -> RuntimeResult<()> {
        match decision {
            GateDecision::Approve | GateDecision::BreakGlass => {
                self.bound_open_gates.shift_remove(&gate);
                self.resume_when_no_gate_is_open(run)?;
            }
            GateDecision::Deny => {
                return Err(RuntimeError::UnsupportedOperation {
                    operation: "bound_deny_requires_atomic_failure",
                });
            }
            GateDecision::RequestMoreEvidence => {}
            GateDecision::Delegate => {
                let delegated_to = record.record.delegated_to.clone();
                let open = self
                    .bound_open_gates
                    .get_mut(&gate)
                    .ok_or(RuntimeError::GateNotOpen { gate })?;
                open.delegated_to = delegated_to;
            }
        }
        Ok(())
    }

    fn fail_bound_gate_run(
        &mut self,
        run: RunId,
        gate: GateId,
        record: BoundGateOutcomeRecord,
    ) -> RuntimeResult<()> {
        self.fail_gate_run(run, gate, |shard| {
            shard.append_bound_gate_failure_strict(record)
        })
    }

    pub(crate) fn escalate_timed_out_bound_gate(
        &mut self,
        run: RunId,
        gate: GateId,
        now_ms: u64,
    ) -> RuntimeResult<BoundGateOutcomeRecord> {
        Self::check_not_future(now_ms)?;
        let open = self.open_bound_gate_for_decision(run, gate)?;
        let state = self.run_state_get(run).ok_or(RuntimeError::RunNotFound)?;
        Self::check_bound_binding(state, &open.gate)?;
        let record = Self::evaluate_bound_gate_timeout(&open, now_ms)?;
        self.fail_bound_gate_run(run, gate, record.clone())?;
        Ok(record)
    }

    fn evaluate_bound_gate_timeout(
        open: &crate::shard::types::BoundOpenGate,
        now_ms: u64,
    ) -> RuntimeResult<BoundGateOutcomeRecord> {
        evaluate_bound_timeout(
            &open.gate,
            &open.requester,
            open.opened_at_ms,
            open.opening_seq,
            now_ms,
        )
        .map_err(|source| RuntimeError::GateEvaluationFailed { source })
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

    /// Refuses a decision that would be too large to journal while the caller can
    /// still be told. Every other refusal is left to the shard.
    pub(crate) fn check_bound_gate_decision_fits(
        &self,
        run: RunId,
        input: &GateDecisionInput,
        operator_trust: OperatorTrust,
    ) -> RuntimeResult<()> {
        let Some(open) = self.bound_open_gates.get(&input.gate) else {
            return Ok(());
        };
        let Ok(record) = Self::evaluate_bound_gate_decision(open, operator_trust, input) else {
            return Ok(());
        };
        let bytes = Self::gate_decision_bound_event_bytes(&record, self.journal_sequence_for(run))?;
        Self::check_gate_decision_size(input.gate, bytes)
    }

    fn legacy_gate_without_binding(gate: GateId) -> RuntimeError {
        RuntimeError::GateEvaluationFailed {
            source: crate::manual_gate::GateError::LegacyGateWithoutBinding { gate: gate.get() },
        }
    }


    pub(crate) fn check_not_future(timestamp_ms: u64) -> RuntimeResult<()> {
        let clock_ms = crate::shard::helpers::submission_time()?;
        Self::check_timestamp_not_future(timestamp_ms, clock_ms)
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

    fn check_processing_deadline(
        open: &crate::shard::types::BoundOpenGate,
        processed_at_ms: u64,
    ) -> RuntimeResult<()> {
        crate::manual_gate::check_live_processing_window(
            &open.gate.gate,
            open.opened_at_ms,
            processed_at_ms,
        )
        .map_err(|source| RuntimeError::GateEvaluationFailed { source })
    }
}
