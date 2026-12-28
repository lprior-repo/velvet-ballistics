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
        Ok((event, _)) => decode_legacy_or_payload_mismatch(envelope, payload, event),
        Err(error) => decode_legacy_or_decode_error(envelope, payload, error),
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
