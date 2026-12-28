#![forbid(unsafe_code)]

use super::super::super::JournalEvent;
use super::super::tags::{
    TAG_GATE_DECISION, TAG_GATE_DECISION_BOUND, TAG_GATE_OPENED, TAG_GATE_OPENED_BOUND,
    TAG_POLICY_DECISION,
};
use super::{serialize_record_kind_variant, serialize_routing_error};
use serde::Serializer;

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
