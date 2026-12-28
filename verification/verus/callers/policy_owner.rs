const CALLS: [&str; 1] = ["policy_owner::matches_owner"];
#[path = "crates/vb_storage/src/events/wire_deserialize_policy.rs"]
mod wire_deserialize_policy {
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
}
#[path = "crates/vb_storage/src/events/wire_serialize_policy.rs"]
mod wire_serialize_policy {
pub(super) fn serialize<S>(event: &JournalEvent, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match event {
        JournalEvent::PolicyDecisionEvent { run, seq, decision } => {
            if !crate::policy_owner::matches_owner(run.get(), decision.ticket.run.get()) {
                return Err(serde::ser::Error::custom(format_args!(
                    "PolicyDecisionEvent outer run {} must equal decision.ticket.run {}",
                    run.get(),
                    decision.ticket.run.get()
                )));
            }
            serialize_record_kind_variant(
                serializer,
                TAG_POLICY_DECISION,
                "PolicyDecisionEvent",
                &(run, seq, decision),
            )
        }
        JournalEvent::GateDecisionEvent { run, seq, record } => {
            if !crate::policy_owner::matches_owner(run.get(), record.run.get()) {
                return Err(serde::ser::Error::custom(format_args!(
                    "GateDecisionEvent outer run {} must equal record.run {}",
                    run.get(),
                    record.run.get()
                )));
            }
            serialize_record_kind_variant(
                serializer,
                TAG_GATE_DECISION,
                "GateDecisionEvent",
                &(run, seq, record),
            )
        }
        JournalEvent::GateOpenedEvent {
            run,
            seq,
            gate,
            opened_at_ms,
            requester,
        } => {
            if !crate::policy_owner::matches_owner(run.get(), gate.run.get()) {
                return Err(serde::ser::Error::custom(format_args!(
                    "GateOpenedEvent outer run {} must equal gate.run {}",
                    run.get(),
                    gate.run.get()
                )));
            }
            serialize_record_kind_variant(
                serializer,
                TAG_GATE_OPENED,
                "GateOpenedEvent",
                &(run, seq, gate, opened_at_ms, requester),
            )
        }
        JournalEvent::GateOpenedBoundEvent {
            run,
            seq,
            gate,
            opened_at_ms,
            requester,
        } => {
            if !crate::policy_owner::matches_owner(run.get(), gate.gate.run.get()) {
                return Err(serde::ser::Error::custom(format_args!(
                    "GateOpenedBoundEvent outer run {} must equal gate.run {}",
                    run.get(),
                    gate.gate.run.get()
                )));
            }
            serialize_record_kind_variant(
                serializer,
                TAG_GATE_OPENED_BOUND,
                "GateOpenedBoundEvent",
                &(run, seq, gate, opened_at_ms, requester),
            )
        }
        JournalEvent::GateDecisionBoundEvent { run, seq, record } => {
            if !crate::policy_owner::matches_owner(run.get(), record.record.run.get()) {
                return Err(serde::ser::Error::custom(format_args!(
                    "GateDecisionBoundEvent outer run {} must equal record.run {}",
                    run.get(),
                    record.record.run.get()
                )));
            }
            serialize_record_kind_variant(
                serializer,
                TAG_GATE_DECISION_BOUND,
                "GateDecisionBoundEvent",
                &(run, seq, record),
            )
        }
        _ => serialize_routing_error::<S>(),
    }
}
}
