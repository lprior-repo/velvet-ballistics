const CALLS: [&str; 3] = ["decode_path::ordinary", "decode_path::stable", "decode_path::legacy"];
#[path = "crates/vb_storage/src/events/wire_deserialize.rs"]
mod wire_deserialize {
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
        // A schema-one ordinal can also parse as a different stable tag.
        // Only the envelope-checked historical decoder can resolve that collision.
        Ok((event, _)) => decode_legacy_journal_event_payload(envelope, payload).map_err(|_| {
            JournalError::RecordKindPayloadMismatch {
                envelope_kind: envelope.record_kind,
                payload_kind: event.record_kind().id(),
            }
        }),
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
    let Ok((tag, _)) = postcard::take_from_bytes::<u16>(payload) else {
        return None;
    };
    if !stable_ticket_gate::eligible(envelope.record_kind, tag) {
        return None;
    }
    let decoded = postcard::take_from_bytes::<StableTagLegacyActionEvent>(payload)
        .map(|(StableTagLegacyActionEvent(event), remainder)| (event, remainder))
        .map_err(JournalError::PostcardDecodeFailed);
    Some(decoded)
}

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
}
#[path = "crates/vb_storage/src/events/wire_legacy.rs"]
mod wire_legacy {
pub(super) fn decode_legacy_journal_event_payload<'payload>(
    envelope: &RecordEnvelope,
    payload: &'payload [u8],
) -> Result<(JournalEvent, &'payload [u8]), JournalError> {
    let schema_one = is_schema_one_envelope(envelope);
    if !schema_one {
        return Err(JournalError::PostcardDecodeFailed(
            postcard::Error::DeserializeBadEncoding,
        ));
    }
    let (event, remainder) = decode_schema_one_legacy_payload(payload)?;
    if crate::decode_path::legacy(
        schema_one,
        envelope.record_kind,
        event.record_kind().id(),
        is_schema_one_shared_envelope_compatible(envelope, &event),
    ) {
        Ok((event, remainder))
    } else {
        Err(JournalError::RecordKindPayloadMismatch {
            envelope_kind: envelope.record_kind,
            payload_kind: event.record_kind().id(),
        })
    }
}
}
#[path = "crates/vb_storage/src/events/wire_legacy_defaults.rs"]
mod endpoint_into_current {
impl LegacyJournalEventMissingDefaults {
    fn into_current(self) -> Option<JournalEvent> {
        match self {
            Self::ActionScheduledTicket {
                run,
                seq,
                ticket,
                input,
                output,
            } => Some(JournalEvent::ActionScheduledTicket {
                run,
                seq,
                ticket: ticket.into_current(),
                input,
                output,
                action_abi_digest: zero_workflow_digest(),
            }),
            Self::ActionCompletedEnvelope {
                run,
                seq,
                ticket,
                output,
                outcome,
                value,
                encoded_len,
                taint,
                value_digest,
            } => Some(JournalEvent::ActionCompletedEnvelope {
                run,
                seq,
                ticket: ticket.into_current(),
                output,
                outcome,
                value,
                encoded_len,
                taint,
                value_digest,
                action_abi_digest: zero_workflow_digest(),
            }),
            Self::SlotWrittenEvent {
                run,
                seq,
                slot,
                value,
                attempt,
            } => Some(JournalEvent::SlotWrittenEvent {
                run,
                seq,
                slot,
                value,
                extra: None,
                attempt,
            }),
            Self::RunAccepted
            | Self::RunAdmission
            | Self::StepStarted
            | Self::StepSucceeded
            | Self::ActionScheduled
            | Self::ActionCompletedEvent
            | Self::ActionFailedEvent
            | Self::ActionAbandoned => None,
        }
    }
}
}
