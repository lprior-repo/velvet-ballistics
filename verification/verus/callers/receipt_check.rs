const CALLS: [&str; 2] = ["receipt_check::bound", "receipt_check::plain"];

#[path = "crates/vb_runtime/src/manual_gate/receipt.rs"]
mod pin_receipt {
pub fn verify_receipt(receipt: &ApprovalReceipt, gate: &ManualGate) -> Result<bool, GateError> {
    if !super::receipt_check::plain(
        matches!(
            receipt.decision,
            GateDecision::Approve | GateDecision::BreakGlass
        ),
        receipt.approver.is_valid(),
        receipt.gate == gate.id,
        receipt.run == gate.run,
        receipt.evidence_bundle_digest == gate.evidence_bundle_digest,
        receipt.prompt_digest == gate.prompt_digest,
    ) {
        return Ok(false);
    }
    let recomputed = compute_receipt_digest(
        receipt.gate.get(),
        receipt.run,
        receipt.decision,
        &receipt.approver,
        receipt.evidence_bundle_digest,
        receipt.prompt_digest,
        receipt.decided_at_ms,
    )?;
    Ok(recomputed == receipt.digest)
}
}

#[path = "crates/vb_runtime/src/manual_gate/bound_receipt.rs"]
mod pin_bound_receipt {
fn receipt_respects_gate_policy(receipt: &BoundApprovalReceipt, gate: &BoundManualGate) -> bool {
    let kind = match receipt.receipt.decision {
        GateDecision::Approve => AuthorizationKind::Approve,
        GateDecision::BreakGlass => AuthorizationKind::BreakGlass,
        GateDecision::Deny | GateDecision::RequestMoreEvidence | GateDecision::Delegate => {
            return false;
        }
    };
    authorize(AuthorizationInput {
        kind,
        high_risk: matches!(gate.gate.risk, RiskClass::High),
        separation_distinct: matches!(
            gate.gate.separation_of_duties,
            SeparationOfDuties::DistinctFromRequester
        ),
        requester_is_approver: receipt.requester == receipt.receipt.approver,
        role_matches: receipt.approver_role == gate.gate.required_role,
        break_glass_allowed: gate.gate.break_glass_allowed,
        // A receipt records no justification, reason or evidence display; evaluation
        // checked those before the receipt existed, so only the policy facts remain here.
        has_justification: true,
        evidence_shown: true,
        evidence_required: false,
        has_reason: true,
        reason_required: false,
    })
    .is_ok()
}

pub fn verify_bound_receipt(
    receipt: &BoundApprovalReceipt,
    gate: &BoundManualGate,
) -> Result<bool, GateError> {
    if !super::receipt_check::bound(
        gate.is_structurally_valid(),
        receipt.action == gate.gate.action,
        receipt.approver_role.is_valid() && receipt.requester.is_valid(),
        receipt_respects_gate_policy(receipt, gate),
        receipt.risk == gate.gate.risk,
        receipt.separation == gate.gate.separation_of_duties,
        receipt.binding == gate.binding,
    ) || !verify_receipt(&receipt.receipt, &gate.gate)?
    {
        return Ok(false);
    }
    Ok(compute_bound_receipt_digest(receipt)? == receipt.digest)
}
}

#[path = "crates/vb_runtime/src/manual_gate/replay.rs"]
mod pin_replay {
pub fn replay_gate_outcome(
    record: &GateOutcomeRecord,
    gate: &ManualGate,
) -> Result<GateReplay, GateError> {
    if !record.matches_gate(gate) {
        return Err(GateError::RecordGateMismatch);
    }
    if !record.is_structurally_valid() {
        return Err(GateError::InvalidRecord);
    }
    let receipt_digest = match (&record.receipt, record.outcome) {
        (Some(receipt), GateOutcome::Approved | GateOutcome::BreakGlassApproved) => {
            Some(receipt.digest)
        }
        (None, _) => None,
        (Some(_), _) => return Err(GateError::ReplayReceiptMismatch),
    };
    Ok(GateReplay {
        gate: record.gate.get(),
        run: record.run,
        outcome: record.outcome,
        decision: record.decision,
        receipt_digest,
        escalated: record.outcome == GateOutcome::Escalated,
    })
}

impl GateLedger {
    pub(crate) fn apply(&mut self, event: &vb_storage::JournalEvent) -> Result<(), GateError> {
        match event {
            vb_storage::JournalEvent::GateOpenedEvent {
                gate,
                opened_at_ms,
                requester,
                ..
            } => insert_open_gate(&mut self.0, gate, *opened_at_ms, requester),
            vb_storage::JournalEvent::GateDecisionEvent { record, .. } => {
                apply_recovery_decision(&mut self.0, record)
            }
            vb_storage::JournalEvent::RunFailedEvent { run, .. } => {
                self.0.retain(|_, open| open.gate.run != *run);
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

fn authorize_record(existing: &OpenGate, record: &GateOutcomeRecord) -> Result<(), GateError> {
    if record.outcome == GateOutcome::Escalated {
        // A timeout has no human decision. Bind it to this opening and its clock.
        if !record.matches_gate(&existing.gate) || record.opened_at_ms != existing.opened_at_ms {
            return Err(GateError::RecordGateMismatch);
        }
        super::bound_open::check_escalation_window(
            &existing.gate,
            existing.opened_at_ms,
            record.decided_at_ms,
        )?;
    } else {
        authorize_recovered_decision(&existing.gate, &existing.requester, record)?;
    }
    Ok(())
}

fn apply_recovery_decision(
    open: &mut IndexMap<vb_core::manual_gate::GateId, OpenGate>,
    record: &GateOutcomeRecord,
) -> Result<(), GateError> {
    if !record.is_structurally_valid() {
        return Err(GateError::InvalidRecord);
    }
    if let Some(existing) = open.get(&record.gate) {
        check_recorded_separation(
            &existing.gate,
            &existing.requester,
            record.outcome,
            record.approver.as_ref(),
        )?;
        authorize_record(existing, record)?;
        if let Some(receipt) = &record.receipt
            && !verify_receipt(receipt, &existing.gate)?
        {
            return Err(GateError::ReplayReceiptMismatch);
        }
    }
    match record.outcome {
        GateOutcome::Approved
        | GateOutcome::Denied
        | GateOutcome::BreakGlassApproved
        | GateOutcome::Escalated => {
            open.shift_remove(&record.gate);
        }
        GateOutcome::Delegated => {
            if let Some(gate) = open.get_mut(&record.gate) {
                gate.delegated_to = record.delegated_to.clone();
            }
        }
        GateOutcome::MoreEvidenceRequested => {}
    }
    Ok(())
}
}
