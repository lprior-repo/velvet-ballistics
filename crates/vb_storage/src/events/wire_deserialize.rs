#![forbid(unsafe_code)]

#[path = "wire_deserialize_action.rs"]
mod action;
#[path = "wire_deserialize_compat.rs"]
mod compat;
#[path = "wire_deserialize_policy.rs"]
mod policy;
#[path = "wire_deserialize_run.rs"]
mod run;
#[path = "wire_deserialize_step.rs"]
mod step;
#[path = "wire_deserialize_wait_ask.rs"]
mod wait_ask;

use super::super::DurableActionOutcome;
use super::super::JournalEvent;
use super::category::{JournalRecordCategory, journal_record_category};
use super::legacy::{LegacyActionTicket, decode_legacy_journal_event_payload};
use super::tags::JOURNAL_EVENT_VARIANTS;
use crate::{JournalError, RecordKind, types::RecordEnvelope};
use serde::{
    Deserialize, Deserializer,
    de::{self, EnumAccess, VariantAccess, Visitor},
};
use std::fmt;
use vb_core::{RunId, SlotIdx, Taint, WorkflowDigest};

struct JournalEventVisitor;

impl<'de> Visitor<'de> for JournalEventVisitor {
    type Value = JournalEvent;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("stable record-kind tagged JournalEvent variant")
    }

    fn visit_enum<A>(self, data: A) -> Result<Self::Value, A::Error>
    where
        A: EnumAccess<'de>,
    {
        let (tag, variant) = data.variant::<u16>()?;
        let kind = record_kind_from_tag::<A::Error>(tag)?;
        deserialize_known_kind(kind, variant)
    }
}

fn record_kind_from_tag<E>(tag: u16) -> Result<RecordKind, E>
where
    E: de::Error,
{
    RecordKind::from_id(tag).ok_or_else(|| E::custom("unknown stable JournalEvent record kind tag"))
}

fn deserialize_known_kind<'de, A>(kind: RecordKind, variant: A) -> Result<JournalEvent, A::Error>
where
    A: de::VariantAccess<'de>,
{
    match journal_record_category(kind) {
        Some(JournalRecordCategory::Continuation) => {
            Err(de::Error::custom("bounded carrier context required"))
        }
        Some(JournalRecordCategory::Run) => run::deserialize(kind, variant),
        Some(JournalRecordCategory::Step) => step::deserialize(kind, variant),
        Some(JournalRecordCategory::Action) => action::deserialize(kind, variant),
        Some(JournalRecordCategory::WaitAsk) => wait_ask::deserialize(kind, variant),
        Some(JournalRecordCategory::Policy) => policy::deserialize(kind, variant),
        Some(JournalRecordCategory::Compat) => compat::deserialize(kind, variant),
        None => Err(de::Error::custom(
            "non-journal record kind tag used for JournalEvent payload",
        )),
    }
}

impl<'de> Deserialize<'de> for JournalEvent {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_enum("JournalEvent", JOURNAL_EVENT_VARIANTS, JournalEventVisitor)
    }
}

pub(crate) fn decode_journal_event_payload_for_envelope<'payload>(
    envelope: &RecordEnvelope,
    payload: &'payload [u8],
) -> Result<(JournalEvent, &'payload [u8]), JournalError> {
    if !crate::decode_path::ordinary(envelope.record_kind, RecordKind::RunContinuation.id()) {
        return Err(JournalError::InvalidEvent);
    }
    match postcard::take_from_bytes::<JournalEvent>(payload) {
        Ok((event, remainder))
            if crate::decode_path::stable(envelope.record_kind, event.record_kind().id()) =>
        {
            Ok((event, remainder))
        }
        Ok((event, _)) => decode_legacy_or_payload_mismatch(envelope, payload, event),
        Err(error) => {
            if let Some(decoded) = decode_stable_tag_legacy_action_ticket(envelope, payload) {
                return decoded;
            }
            decode_legacy_or_decode_error(envelope, payload, error)
        }
    }
}

fn decode_stable_tag_legacy_action_ticket<'payload>(
    envelope: &RecordEnvelope,
    payload: &'payload [u8],
) -> Option<Result<(JournalEvent, &'payload [u8]), JournalError>> {
    let kind = RecordKind::from_id(envelope.record_kind)?;
    if !matches!(
        kind,
        RecordKind::ActionAbandoned
            | RecordKind::ActionScheduledTicket
            | RecordKind::ActionCompletedEnvelope
    ) {
        return None;
    }
    let Ok((tag, _)) = postcard::take_from_bytes::<u16>(payload) else {
        return None;
    };
    if tag != kind.id() {
        return None;
    }
    let decoded = postcard::take_from_bytes::<StableTagLegacyActionEvent>(payload)
        .map(|(StableTagLegacyActionEvent(event), remainder)| (event, remainder))
        .map_err(JournalError::PostcardDecodeFailed);
    Some(decoded)
}

struct StableTagLegacyActionEvent(JournalEvent);

impl<'de> Deserialize<'de> for StableTagLegacyActionEvent {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct Visitor;

        impl<'de> de::Visitor<'de> for Visitor {
            type Value = StableTagLegacyActionEvent;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("stable-tagged legacy action ticket event")
            }

            fn visit_enum<A>(self, data: A) -> Result<Self::Value, A::Error>
            where
                A: EnumAccess<'de>,
            {
                let (tag, variant) = data.variant::<u16>()?;
                let event = match RecordKind::from_id(tag) {
                    Some(RecordKind::ActionAbandoned) => {
                        let (run, seq, ticket) =
                            variant
                                .newtype_variant::<(RunId, crate::EventSeq, LegacyActionTicket)>(
                                )?;
                        JournalEvent::ActionAbandoned {
                            run,
                            seq,
                            ticket: ticket.into_current(),
                        }
                    }
                    Some(RecordKind::ActionScheduledTicket) => {
                        let (run, seq, ticket, input, output, action_abi_digest) = variant
                            .newtype_variant::<(
                                RunId,
                                crate::EventSeq,
                                LegacyActionTicket,
                                SlotIdx,
                                SlotIdx,
                                WorkflowDigest,
                            )>()?;
                        JournalEvent::ActionScheduledTicket {
                            run,
                            seq,
                            ticket: ticket.into_current(),
                            input,
                            output,
                            action_abi_digest,
                        }
                    }
                    Some(RecordKind::ActionCompletedEnvelope) => {
                        let (
                            run,
                            seq,
                            ticket,
                            output,
                            outcome,
                            value,
                            encoded_len,
                            taint,
                            value_digest,
                            action_abi_digest,
                        ) = variant.newtype_variant::<(
                            RunId,
                            crate::EventSeq,
                            LegacyActionTicket,
                            SlotIdx,
                            DurableActionOutcome,
                            Vec<u8>,
                            u32,
                            Taint,
                            [u8; 32],
                            WorkflowDigest,
                        )>()?;
                        JournalEvent::ActionCompletedEnvelope {
                            run,
                            seq,
                            ticket: ticket.into_current(),
                            output,
                            outcome,
                            value,
                            encoded_len,
                            taint,
                            value_digest,
                            action_abi_digest,
                        }
                    }
                    _ => return Err(de::Error::custom("not a legacy action ticket tag")),
                };
                Ok(StableTagLegacyActionEvent(event))
            }
        }

        deserializer.deserialize_enum("JournalEvent", JOURNAL_EVENT_VARIANTS, Visitor)
    }
}

fn decode_legacy_or_payload_mismatch<'payload>(
    envelope: &RecordEnvelope,
    payload: &'payload [u8],
    stable_event: JournalEvent,
) -> Result<(JournalEvent, &'payload [u8]), JournalError> {
    match decode_legacy_journal_event_payload(envelope, payload) {
        Ok(decoded) => Ok(decoded),
        Err(_) => Err(JournalError::RecordKindPayloadMismatch {
            envelope_kind: envelope.record_kind,
            payload_kind: stable_event.record_kind().id(),
        }),
    }
}

fn decode_legacy_or_decode_error<'payload>(
    envelope: &RecordEnvelope,
    payload: &'payload [u8],
    stable_error: postcard::Error,
) -> Result<(JournalEvent, &'payload [u8]), JournalError> {
    match decode_legacy_journal_event_payload(envelope, payload) {
        Ok(decoded) => Ok(decoded),
        Err(_) => Err(JournalError::PostcardDecodeFailed(stable_error)),
    }
}
