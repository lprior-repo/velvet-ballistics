#![forbid(unsafe_code)]

use crate::{
    JournalError,
    records::{
        BlobRecord, CompiledIrRecord, IndexActionRecord, IndexStatusRecord, IndexWorkflowRecord,
        RunHeaderRecord, WorkflowSourceRecord,
    },
    recovery::RunSnapshot,
    types::RecordEnvelope,
};
use serde::de::DeserializeOwned;

pub trait EnforceKindParity: Sized {
    fn decode_payload<'payload>(
        envelope: &RecordEnvelope,
        payload: &'payload [u8],
    ) -> Result<(Self, &'payload [u8]), JournalError>
    where
        Self: DeserializeOwned,
    {
        let _ = envelope;
        postcard::take_from_bytes(payload).map_err(JournalError::PostcardDecodeFailed)
    }

    fn enforce_kind_parity(envelope: &RecordEnvelope, value: &Self) -> Result<(), JournalError> {
        let _ = (envelope, value);
        Ok(())
    }
}

impl EnforceKindParity for crate::JournalEvent {
    fn decode_payload<'payload>(
        envelope: &RecordEnvelope,
        payload: &'payload [u8],
    ) -> Result<(Self, &'payload [u8]), JournalError> {
        crate::events::decode_journal_event_payload_for_envelope(envelope, payload)
    }

    fn enforce_kind_parity(envelope: &RecordEnvelope, value: &Self) -> Result<(), JournalError> {
        super::validate_decoded_journal_event_record_kind(envelope, value)?;
        if !value.is_valid() {
            return Err(JournalError::InvalidEvent);
        }
        Ok(())
    }
}

impl EnforceKindParity for WorkflowSourceRecord {}
impl EnforceKindParity for CompiledIrRecord {}
impl EnforceKindParity for BlobRecord {}
impl EnforceKindParity for RunSnapshot {}
impl EnforceKindParity for RunHeaderRecord {
    fn enforce_kind_parity(envelope: &RecordEnvelope, _: &Self) -> Result<(), JournalError> {
        if envelope.record_kind != crate::records::RecordKind::RunHeader.id() {
            return Err(JournalError::RecordKindPayloadMismatch {
                envelope_kind: envelope.record_kind,
                payload_kind: crate::records::RecordKind::RunHeader.id(),
            });
        }
        Ok(())
    }
}
impl EnforceKindParity for IndexStatusRecord {}
impl EnforceKindParity for IndexWorkflowRecord {}
impl EnforceKindParity for IndexActionRecord {}
