#![forbid(unsafe_code)]

use super::super::super::JournalEvent;
use crate::RecordKind;
use serde::de::{self, VariantAccess};

pub(super) fn deserialize<'de, A>(kind: RecordKind, variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    match kind {
        RecordKind::PolicyDecision => deserialize_policy_decision(variant),
        RecordKind::GateDecision => deserialize_gate_decision(variant),
        RecordKind::GateOpened => deserialize_gate_opened(variant),
        RecordKind::GateOpenedBound => deserialize_gate_opened_bound(variant),
        RecordKind::GateDecisionBound => deserialize_gate_decision_bound(variant),
        RecordKind::CapabilityGrant => Err(de::Error::custom(
            "capability grant records are retired; reissue under the scoped grant lifecycle",
        )),
        _ => Err(de::Error::custom(
            "record kind is not a policy decision event",
        )),
    }
}

fn deserialize_gate_decision<'de, A>(variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    let payload: (
        vb_core::RunId,
        crate::EventSeq,
        vb_core::manual_gate::GateOutcomeRecord,
    ) = variant.newtype_variant()?;
    let (run, seq, record) = payload;
    if !crate::policy_owner::matches_owner(run.get(), record.run.get()) {
        return Err(de::Error::custom(format_args!(
            "GateDecisionEvent outer run {} must equal record.run {}",
            run.get(),
            record.run.get()
        )));
    }
    Ok(JournalEvent::GateDecisionEvent {
        run,
        seq,
        record: Box::new(record),
    })
}

fn deserialize_gate_opened<'de, A>(variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    let payload: (
        vb_core::RunId,
        crate::EventSeq,
        vb_core::manual_gate::ManualGate,
        u64,
        vb_core::manual_gate::ApproverId,
    ) = variant.newtype_variant()?;
    let (run, seq, gate, opened_at_ms, requester) = payload;
    if !crate::policy_owner::matches_owner(run.get(), gate.run.get()) {
        return Err(de::Error::custom(format_args!(
            "GateOpenedEvent outer run {} must equal gate.run {}",
            run.get(),
            gate.run.get()
        )));
    }
    Ok(JournalEvent::GateOpenedEvent {
        run,
        seq,
        gate,
        opened_at_ms,
        requester,
    })
}

fn deserialize_gate_opened_bound<'de, A>(variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    let payload: (
        vb_core::RunId,
        crate::EventSeq,
        vb_core::manual_gate::BoundManualGate,
        u64,
        vb_core::manual_gate::ApproverId,
    ) = variant.newtype_variant()?;
    let (run, seq, gate, opened_at_ms, requester) = payload;
    if !crate::policy_owner::matches_owner(run.get(), gate.gate.run.get()) {
        return Err(de::Error::custom(format_args!(
            "GateOpenedBoundEvent outer run {} must equal gate.run {}",
            run.get(),
            gate.gate.run.get()
        )));
    }
    Ok(JournalEvent::GateOpenedBoundEvent {
        run,
        seq,
        gate,
        opened_at_ms,
        requester,
    })
}

fn deserialize_gate_decision_bound<'de, A>(variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    let payload: (
        vb_core::RunId,
        crate::EventSeq,
        vb_core::manual_gate::BoundGateOutcomeRecord,
    ) = variant.newtype_variant()?;
    let (run, seq, record) = payload;
    if !crate::policy_owner::matches_owner(run.get(), record.record.run.get()) {
        return Err(de::Error::custom(format_args!(
            "GateDecisionBoundEvent outer run {} must equal record.run {}",
            run.get(),
            record.record.run.get()
        )));
    }
    Ok(JournalEvent::GateDecisionBoundEvent {
        run,
        seq,
        record: Box::new(record),
    })
}

fn deserialize_policy_decision<'de, A>(variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    let payload: (
        vb_core::RunId,
        crate::EventSeq,
        vb_core::policy::DecisionRecord,
    ) = variant.newtype_variant()?;
    let (run, seq, decision) = payload;
    if !crate::policy_owner::matches_owner(run.get(), decision.ticket.run.get()) {
        return Err(de::Error::custom(format_args!(
            "PolicyDecisionEvent outer run {} must equal decision.ticket.run {}",
            run.get(),
            decision.ticket.run.get()
        )));
    }
    Ok(JournalEvent::PolicyDecisionEvent { run, seq, decision })
}
