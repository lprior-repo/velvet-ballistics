use super::bound::BoundGateReplay;
use super::bound_open::{check_admitted_decision, check_bound_open, check_recorded_separation};
use super::bound_receipt::verify_bound_receipt;
use super::errors::GateError;
use crate::shard::types::BoundOpenGate;
use indexmap::IndexMap;
use std::collections::BTreeSet;
use vb_core::ids::RunId;
use vb_core::manual_gate::{
    ApproverId, BoundGateOutcomeRecord, BoundManualGate, GateDigest, GateOutcome,
};

#[cfg(test)]
pub(crate) fn reconstruct_bound_open_gates(
    events: &[vb_storage::JournalEvent],
) -> Result<Vec<BoundOpenGate>, GateError> {
    walk_bound_history(events, |_| {}).map(|ledger| ledger.open())
}

pub(super) fn walk_bound_history(
    events: &[vb_storage::JournalEvent],
    mut on_decision: impl FnMut(&BoundGateOutcomeRecord),
) -> Result<BoundLedger, GateError> {
    let mut ledger = BoundLedger::default();
    for event in events {
        ledger.apply(event)?;
        if let vb_storage::JournalEvent::GateDecisionBoundEvent { record, .. } = event {
            on_decision(record);
        }
    }
    Ok(ledger)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct BoundLedger {
    open: IndexMap<u64, BoundOpenGate>,
    closed: BTreeSet<u64>,
    seen_receipts: IndexMap<GateDigest, u64>,
}

/// A ledger as an image holds it: the open gates and the used receipts in their order.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct StoredBoundLedger {
    open: Vec<BoundOpenGate>,
    closed: BTreeSet<u64>,
    seen_receipts: Vec<(GateDigest, u64)>,
}

impl BoundLedger {
    pub(crate) fn stored(&self) -> StoredBoundLedger {
        StoredBoundLedger {
            open: self.open(),
            closed: self.closed.clone(),
            seen_receipts: self.seen_receipts.iter().map(|(d, g)| (*d, *g)).collect(),
        }
    }

    pub(crate) fn from_stored(stored: StoredBoundLedger) -> Self {
        let open = stored.open.into_iter();
        Self {
            open: open.map(|gate| (gate.gate.gate.id.get(), gate)).collect(),
            closed: stored.closed,
            seen_receipts: stored.seen_receipts.into_iter().collect(),
        }
    }

    pub(crate) fn apply(&mut self, event: &vb_storage::JournalEvent) -> Result<(), GateError> {
        match event {
            vb_storage::JournalEvent::GateOpenedBoundEvent {
                gate,
                seq,
                opened_at_ms,
                requester,
                ..
            } => self.open_gate(gate, seq.get(), *opened_at_ms, requester)?,
            vb_storage::JournalEvent::GateDecisionBoundEvent { record, .. } => {
                self.admit_decision(record)?;
            }
            vb_storage::JournalEvent::RunFailedEvent { run, .. } => self.close_failed_run(*run),
            _ => {}
        }
        Ok(())
    }

    pub(super) fn open_gate(
        &mut self,
        gate: &BoundManualGate,
        opening_seq: u64,
        opened_at_ms: u64,
        requester: &ApproverId,
    ) -> Result<(), GateError> {
        check_bound_open(gate, opened_at_ms, requester)?;
        let gate_id = gate.gate.id.get();
        if self.open.contains_key(&gate_id) {
            return Err(GateError::ReplayDuplicateOpen { gate: gate_id });
        }
        self.closed.remove(&gate_id);
        self.open.insert(
            gate_id,
            BoundOpenGate {
                gate: gate.clone(),
                opened_at_ms,
                opening_seq,
                requester: requester.clone(),
                delegated_to: None,
            },
        );
        Ok(())
    }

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

    fn record_bound_receipt(
        &mut self,
        record: &BoundGateOutcomeRecord,
        gate_id: u64,
    ) -> Result<(), GateError> {
        if let Some(receipt) = &record.bound_receipt
            && self.seen_receipts.insert(receipt.digest, gate_id).is_some()
        {
            return Err(GateError::ReplayDuplicateBoundReceipt { gate: gate_id });
        }
        Ok(())
    }

    fn missing_open_error(&self, gate_id: u64) -> GateError {
        if self.closed.contains(&gate_id) {
            GateError::ReplayDecisionAfterClose { gate: gate_id }
        } else {
            GateError::ReplayDecisionWithoutOpenGate { gate: gate_id }
        }
    }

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

    pub(super) fn close_failed_run(&mut self, run: RunId) {
        let gate_ids: Vec<u64> = self
            .open
            .iter()
            .filter(|(_, open)| open.gate.gate.run == run)
            .map(|(gate_id, _)| *gate_id)
            .collect();
        for gate_id in gate_ids {
            self.open.shift_remove(&gate_id);
            self.closed.insert(gate_id);
        }
    }

    pub(crate) fn open(&self) -> Vec<BoundOpenGate> {
        self.open.values().cloned().collect()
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
    // Receipt verification cannot see the recorded reason or evidence display.
    if record.record.outcome != GateOutcome::Escalated {
        super::replay::authorize_recovered_decision(&gate.gate, requester, &record.record)?;
    }
    Ok(())
}

pub(super) fn bound_replay(record: &BoundGateOutcomeRecord) -> BoundGateReplay {
    BoundGateReplay {
        gate: record.record.gate.get(),
        run: record.record.run,
        outcome: record.record.outcome,
        decision: record.record.decision,
        bound_receipt_digest: record.bound_receipt.as_ref().map(|receipt| receipt.digest),
        escalated: record.record.outcome == GateOutcome::Escalated,
    }
}
