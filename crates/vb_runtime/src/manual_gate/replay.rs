use super::bound_open::check_recorded_separation;
use super::errors::GateError;
use super::receipt::verify_receipt;
use crate::shard::types::OpenGate;
use indexmap::IndexMap;
use vb_core::ids::RunId;
use vb_core::manual_gate::{
    ApproverId, AuthorizationInput, AuthorizationKind, AuthorizationRefusal, GateDecision,
    GateDigest, GateOutcome, GateOutcomeRecord, ManualGate, RiskClass, SeparationOfDuties,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateReplay {
    pub gate: u64,
    pub run: RunId,
    pub outcome: GateOutcome,
    pub decision: Option<GateDecision>,
    pub receipt_digest: Option<GateDigest>,
    pub escalated: bool,
}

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

pub fn replay_gate_history(
    events: &[vb_storage::JournalEvent],
) -> Result<Vec<GateReplay>, GateError> {
    let mut replays = Vec::new();
    for event in events {
        if let vb_storage::JournalEvent::GateDecisionEvent { record, .. } = event {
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
            replays.push(GateReplay {
                gate: record.gate.get(),
                run: record.run,
                outcome: record.outcome,
                decision: record.decision,
                receipt_digest,
                escalated: record.outcome == GateOutcome::Escalated,
            });
        }
    }
    Ok(replays)
}

pub fn gate_decision_event(
    run: RunId,
    seq: vb_storage::EventSeq,
    record: GateOutcomeRecord,
) -> vb_storage::JournalEvent {
    vb_storage::JournalEvent::GateDecisionEvent {
        run,
        seq,
        record: Box::new(record),
    }
}

pub fn gate_opened_event(
    gate: ManualGate,
    opened_at_ms: u64,
    requester: ApproverId,
    seq: vb_storage::EventSeq,
) -> vb_storage::JournalEvent {
    vb_storage::JournalEvent::GateOpenedEvent {
        run: gate.run,
        seq,
        gate,
        opened_at_ms,
        requester,
    }
}

#[cfg(test)]
pub(crate) fn reconstruct_open_gates(
    events: &[vb_storage::JournalEvent],
) -> Result<Vec<OpenGate>, GateError> {
    let mut ledger = GateLedger::default();
    events.iter().try_for_each(|event| ledger.apply(event))?;
    Ok(ledger.open())
}

/// The gates that are open behind the rows seen so far, in the order of their opening.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct GateLedger(IndexMap<vb_core::manual_gate::GateId, OpenGate>);

impl GateLedger {
    pub(crate) fn from_open(open: Vec<OpenGate>) -> Self {
        Self(open.into_iter().map(|gate| (gate.gate.id, gate)).collect())
    }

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

    pub(crate) fn open(&self) -> Vec<OpenGate> {
        self.0.values().cloned().collect()
    }
}

fn insert_open_gate(
    open: &mut IndexMap<vb_core::manual_gate::GateId, OpenGate>,
    gate: &ManualGate,
    opened_at_ms: u64,
    requester: &ApproverId,
) -> Result<(), GateError> {
    if !gate.is_structurally_valid() || !requester.is_valid() {
        return Err(GateError::ReplayInvalidGate);
    }
    if open.contains_key(&gate.id) {
        return Err(GateError::ReplayDuplicateOpen {
            gate: gate.id.get(),
        });
    }
    open.insert(
        gate.id,
        OpenGate {
            gate: gate.clone(),
            opened_at_ms,
            requester: requester.clone(),
            delegated_to: None,
        },
    );
    Ok(())
}

pub(super) fn authorize_recovered_decision(
    gate: &ManualGate,
    requester: &ApproverId,
    record: &GateOutcomeRecord,
) -> Result<(), GateError> {
    let decision = record.decision.ok_or(GateError::InvalidRecord)?;
    super::recovery_authorization::authorize_recovered(
        decision,
        AuthorizationInput {
            kind: AuthorizationKind::RoleOnly,
            high_risk: matches!(gate.risk, RiskClass::High),
            separation_distinct: requires_distinct_approver(gate),
            requester_is_approver: record.approver.as_ref() == Some(requester),
            role_matches: record.approver_role.as_ref() == Some(&gate.required_role),
            break_glass_allowed: gate.break_glass_allowed,
            has_justification: has_text(record.break_glass_justification.as_deref()),
            evidence_shown: record.evidence_shown,
            evidence_required: gate.evidence_display_required(),
            has_reason: has_text(record.reason.as_deref()),
            reason_required: gate.approval_reason_required,
        },
    )
    .map_err(|refusal| recovery_refusal(gate, record, refusal))
}

fn requires_distinct_approver(gate: &ManualGate) -> bool {
    matches!(
        gate.separation_of_duties,
        SeparationOfDuties::DistinctFromRequester
    )
}

fn has_text(value: Option<&str>) -> bool {
    value.is_some_and(|text| !text.trim().is_empty())
}

fn recovery_refusal(
    gate: &ManualGate,
    record: &GateOutcomeRecord,
    refusal: AuthorizationRefusal,
) -> GateError {
    match refusal {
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
    }
}

fn authorize_record(existing: &OpenGate, record: &GateOutcomeRecord) -> Result<(), GateError> {
    check_recorded_separation(
        &existing.gate,
        &existing.requester,
        record.outcome,
        record.approver.as_ref(),
    )?;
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
