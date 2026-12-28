#![forbid(unsafe_code)]

use super::super::JournalEvent;
use crate::compat::CompatibilityClass;
use crate::{RecordKind, codec::validation::is_schema_one_version, types::RecordEnvelope};

pub(super) fn is_schema_one_envelope(envelope: &RecordEnvelope) -> bool {
    is_schema_one_version(envelope.schema_version)
}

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

pub(crate) fn is_schema_one_shared_envelope_compatible(
    envelope: &RecordEnvelope,
    event: &JournalEvent,
) -> bool {
    if !is_schema_one_envelope(envelope) {
        return false;
    }
    match schema_one_shared_envelope_kind(event) {
        Some(kind) => envelope.record_kind == kind.id(),
        None => false,
    }
}

fn schema_one_shared_envelope_kind(event: &JournalEvent) -> Option<RecordKind> {
    match event {
        JournalEvent::StepSucceeded { .. } => Some(RecordKind::SlotWritten),
        JournalEvent::ActionScheduledTicket { .. } => Some(RecordKind::ActionScheduled),
        JournalEvent::ActionCompletedEnvelope { .. } => Some(RecordKind::ActionCompleted),
        _ => None,
    }
}
