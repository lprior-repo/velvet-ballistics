const CALLS: [&str; 5] = ["gate_replay::delegated", "gate_replay::distinct", "gate_replay::opening", "gate_replay::separated", "gate_replay::terminal"];

#[path = "crates/vb_runtime/src/manual_gate/bound_open.rs"]
mod pin_bound_open {
pub(crate) fn decision_matches_opening(
    record: &BoundGateOutcomeRecord,
    requester: &ApproverId,
    opened_at_ms: u64,
    opening_seq: u64,
) -> bool {
    super::gate_replay::opening(
        record.record.requester == *requester,
        record.record.opened_at_ms == opened_at_ms,
        record.opening_seq.get() == opening_seq,
    )
}

pub(crate) fn check_recorded_separation(
    gate: &ManualGate,
    requester: &ApproverId,
    outcome: GateOutcome,
    approver: Option<&ApproverId>,
) -> Result<(), GateError> {
    let approving = matches!(
        outcome,
        GateOutcome::Approved | GateOutcome::BreakGlassApproved
    );
    if !super::gate_replay::separated(
        approving,
        gate.separation_applies(),
        approver == Some(requester),
    ) {
        return Err(GateError::ReplaySeparationViolation {
            gate: gate.id.get(),
        });
    }
    Ok(())
}

pub(crate) fn check_admitted_decision(
    record: &BoundGateOutcomeRecord,
    gate: &BoundManualGate,
    requester: &ApproverId,
    opened_at_ms: u64,
    opening_seq: u64,
) -> Result<(), GateError> {
    if !record.matches_bound_gate(gate)
        || !decision_matches_opening(record, requester, opened_at_ms, opening_seq)
    {
        return Err(GateError::ReplayBoundGateMismatch {
            gate: gate.gate.id.get(),
        });
    }
    check_recorded_window(
        &gate.gate,
        opened_at_ms,
        record.record.outcome,
        record.record.decided_at_ms,
    )
}
}

#[path = "crates/vb_runtime/src/manual_gate/bound_recovery.rs"]
mod pin_bound_recovery {
pub(super) fn walk_bound_history(
    events: &[vb_storage::JournalEvent],
    mut on_decision: impl FnMut(&BoundGateOutcomeRecord),
) -> Result<BoundLedger, GateError> {
    let mut ledger = BoundLedger::default();
    for event in events {
        match event {
            vb_storage::JournalEvent::GateOpenedBoundEvent {
                gate,
                seq,
                opened_at_ms,
                requester,
                ..
            } => ledger.open_gate(gate, seq.get(), *opened_at_ms, requester)?,
            vb_storage::JournalEvent::GateDecisionBoundEvent { record, .. } => {
                ledger.admit_decision(record)?;
                on_decision(record);
            }
            vb_storage::JournalEvent::RunFailedEvent { run, .. } => ledger.close_failed_run(*run),
            _ => {}
        }
    }
    Ok(ledger)
}

impl BoundLedger {
    pub(super) fn admit_decision(
        &mut self,
        record: &BoundGateOutcomeRecord,
    ) -> Result<(), GateError> {
        if !record.is_structurally_valid() {
            return Err(GateError::InvalidRecord);
        }
        let gate_id = record.record.gate.get();
        let Some(existing) = self.open.get(&gate_id) else {
            return Err(self.missing_open_error(gate_id));
        };
        validate_bound_replay(
            record,
            &existing.gate,
            &existing.requester,
            existing.opened_at_ms,
            existing.opening_seq,
        )?;
        Self::check_delegate(existing, record, gate_id)?;
        check_delegation_target(record)?;
        self.record_bound_receipt(record, gate_id)?;
        apply_bound_outcome(&mut self.open, gate_id, record);
        if !self.open.contains_key(&gate_id) {
            self.closed.insert(gate_id);
        }
        Ok(())
    }
}

impl BoundLedger {
    fn check_delegate(
        existing: &BoundOpenGate,
        record: &BoundGateOutcomeRecord,
        gate_id: u64,
    ) -> Result<(), GateError> {
        match &existing.delegated_to {
            Some(delegate)
                if !super::gate_replay::delegated(
                    record.record.outcome == GateOutcome::Escalated,
                    record.record.approver.as_ref() == Some(delegate),
                ) =>
            {
                Err(GateError::ReplayWrongDelegate { gate: gate_id })
            }
            _ => Ok(()),
        }
    }
}

fn check_delegation_target(record: &BoundGateOutcomeRecord) -> Result<(), GateError> {
    if record.record.outcome != GateOutcome::Delegated {
        return Ok(());
    }
    let Some(target) = &record.record.delegated_to else {
        return Err(GateError::DelegateTargetMissing);
    };
    if !target.is_valid() {
        return Err(GateError::InvalidApprover);
    }
    if !super::gate_replay::distinct(record.record.approver.as_ref() == Some(target)) {
        return Err(GateError::DelegateTargetIsApprover);
    }
    Ok(())
}

fn apply_bound_outcome(
    open: &mut IndexMap<u64, BoundOpenGate>,
    gate_id: u64,
    record: &BoundGateOutcomeRecord,
) {
    if bound_outcome_is_terminal(record.record.outcome) {
        open.shift_remove(&gate_id);
    } else if record.record.outcome == GateOutcome::Delegated
        && let Some(gate) = open.get_mut(&gate_id)
    {
        gate.delegated_to = record.record.delegated_to.clone();
    }
}

fn bound_outcome_is_terminal(outcome: GateOutcome) -> bool {
    super::gate_replay::terminal(
        matches!(
            outcome,
            GateOutcome::Approved | GateOutcome::BreakGlassApproved
        ),
        outcome == GateOutcome::Denied,
        outcome == GateOutcome::Escalated,
    )
}

fn validate_bound_replay(
    record: &BoundGateOutcomeRecord,
    gate: &BoundManualGate,
    requester: &ApproverId,
    opened_at_ms: u64,
    opening_seq: u64,
) -> Result<(), GateError> {
    check_admitted_decision(record, gate, requester, opened_at_ms, opening_seq)?;
    check_recorded_separation(
        &gate.gate,
        requester,
        record.record.outcome,
        record.record.approver.as_ref(),
    )?;
    if let Some(receipt) = &record.bound_receipt
        && !verify_bound_receipt(receipt, gate)?
    {
        return Err(GateError::BoundReceiptMismatch);
    }
    Ok(())
}
}

#[path = "crates/vb_runtime/src/manual_gate/bound.rs"]
mod pin_bound {
fn validate_bound_gate(gate: &BoundManualGate) -> Result<(), GateError> {
    if !gate.is_structurally_valid() {
        return Err(GateError::InvalidGate);
    }
    Ok(())
}

fn validate_bound_outcome(
    outcome: BoundGateOutcomeRecord,
) -> Result<BoundGateOutcomeRecord, GateError> {
    if !outcome.is_structurally_valid() {
        return Err(GateError::InvalidRecord);
    }
    Ok(outcome)
}

pub fn replay_bound_gate_history(
    events: &[vb_storage::JournalEvent],
) -> Result<Vec<BoundGateReplay>, GateError> {
    let mut replays = Vec::new();
    walk_bound_history(events, |record| replays.push(bound_replay(record)))?;
    Ok(replays)
}
}
