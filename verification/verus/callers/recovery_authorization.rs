const CALLS: [&str; 2] = [
    "recovery_authorization::recovery_authorization_kind",
    "recovery_authorization::authorize_recovered",
];

#[path = "crates/vb_runtime/src/manual_gate/replay.rs"]
mod pin_replay {
fn authorize_recovered_decision(
    gate: &ManualGate,
    requester: &ApproverId,
    record: &GateOutcomeRecord,
) -> Result<(), GateError> {
    let Some(decision) = record.decision else {
        return if record.outcome == GateOutcome::Escalated {
            Ok(())
        } else {
            Err(GateError::InvalidRecord)
        };
    };
    authorize_recovered(
        decision,
        AuthorizationInput {
            kind: AuthorizationKind::RoleOnly,
            high_risk: matches!(gate.risk, RiskClass::High),
            separation_distinct: matches!(
                gate.separation_of_duties,
                SeparationOfDuties::DistinctFromRequester
            ),
            requester_is_approver: record.approver.as_ref() == Some(requester),
            role_matches: record.approver_role.as_ref() == Some(&gate.required_role),
            break_glass_allowed: gate.break_glass_allowed,
            has_justification: record
                .break_glass_justification
                .as_ref()
                .is_some_and(|text| !text.trim().is_empty()),
            evidence_shown: record.evidence_shown,
            evidence_required: gate.evidence_display_required(),
            has_reason: record
                .reason
                .as_ref()
                .is_some_and(|text| !text.trim().is_empty()),
            reason_required: gate.approval_reason_required,
        },
    )
    .map_err(|refusal| match refusal {
        AuthorizationRefusal::WrongRole => GateError::WrongRole {
            required: gate.required_role.name().to_string(),
            actual: record
                .approver_role
                .as_ref()
                .map_or_else(|| "<missing>".to_string(), |role| role.name().to_string()),
        },
        AuthorizationRefusal::ReasonRequired => GateError::ReasonRequired,
        AuthorizationRefusal::EvidenceNotShown => GateError::EvidenceNotShown,
        AuthorizationRefusal::SeparationOfDutiesViolation => GateError::SeparationOfDutiesViolation,
        AuthorizationRefusal::BreakGlassNotAllowed => GateError::BreakGlassNotAllowed,
        AuthorizationRefusal::BreakGlassJustificationRequired => {
            GateError::BreakGlassJustificationRequired
        }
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
            _ => Ok(()),
        }
    }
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
        authorize_recovered_decision(&existing.gate, &existing.requester, record)?;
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
