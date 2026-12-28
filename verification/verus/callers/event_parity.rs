const CALLS: [&str; 2] = ["event_parity::parity", "event_parity::valid_event"];
#[path = "crates/vb_storage/src/codec/mod.rs"]
mod codec {
pub fn validate_journal_event_record_kind(
    envelope: &RecordEnvelope,
    event: &JournalEvent,
) -> Result<(), JournalError> {
    let payload_kind = event.record_kind().id();
    if matches!(
        crate::event_parity::parity(true, envelope.record_kind == payload_kind, false),
        crate::event_parity::Parity::Exact
    ) {
        Ok(())
    } else {
        Err(JournalError::RecordKindPayloadMismatch {
            envelope_kind: envelope.record_kind,
            payload_kind,
        })
    }
}
pub(crate) fn validate_decoded_journal_event_record_kind(
    envelope: &RecordEnvelope,
    event: &JournalEvent,
) -> Result<(), JournalError> {
    let payload_kind = event.record_kind().id();
    if !matches!(
        crate::event_parity::parity(
            true,
            envelope.record_kind == payload_kind,
            crate::events::is_schema_one_shared_envelope_compatible(envelope, event)
        ),
        crate::event_parity::Parity::Mismatch
    ) {
        Ok(())
    } else {
        Err(JournalError::RecordKindPayloadMismatch {
            envelope_kind: envelope.record_kind,
            payload_kind,
        })
    }
}
}
#[path = "crates/vb_storage/src/events/wire_compat.rs"]
mod wire_compat {
pub fn classify_journal_envelope(
    envelope: &RecordEnvelope,
    event: &JournalEvent,
) -> CompatibilityClass {
    use crate::event_parity::Parity;
    match crate::event_parity::parity(
        is_schema_one_envelope(envelope),
        envelope.record_kind == event.record_kind().id(),
        is_schema_one_shared_envelope_compatible(envelope, event),
    ) {
        Parity::Exact => CompatibilityClass::Identical,
        Parity::Shared => CompatibilityClass::BackwardCompatible,
        Parity::Mismatch => CompatibilityClass::Rejected,
    }
}
}
#[path = "crates/vb_storage/src/events/validity.rs"]
mod validity {
impl JournalEvent {
    pub const fn is_valid(&self) -> bool {
        crate::event_parity::valid_event(
            self.run_id().get(),
            self.seq().get(),
            self.has_valid_attempt(),
        )
    }
}
}
