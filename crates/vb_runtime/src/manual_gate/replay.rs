use super::bound_open::check_recorded_separation;
use super::errors::GateError;
use super::receipt::verify_receipt;
use crate::shard::types::OpenGate;
use indexmap::IndexMap;
use vb_core::ids::RunId;
use vb_core::manual_gate::{
    ApproverId, GateDecision, GateDigest, GateOutcome, GateOutcomeRecord, ManualGate,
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
