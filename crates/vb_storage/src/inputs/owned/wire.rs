use super::OwnedInputError;
use crate::{JournalError, RecordEnvelope, RecordKind, codec::EnforceKindParity};
use vb_core::value_store::ValueStoreCheckpointV1;
use vb_core::workflow::{CompiledInputSlot, ResourceContract};
use vb_core::{RunId, SlotIdx, SlotValue, Taint, WorkflowDigest};

pub(super) const VERSION: u16 = 2;
const DOMAIN: &str = "velvet-ballistics/owned-run-inputs/v1";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Body {
    pub(super) version: u16,
    pub(super) run: RunId,
    pub(super) artifact: WorkflowDigest,
    pub(super) workflow: WorkflowDigest,
    pub(super) source: WorkflowDigest,
    pub(super) slots: u16,
    pub(super) inputs: Box<[CompiledInputSlot]>,
    pub(super) resources: ResourceContract,
    pub(super) roots: Box<[(SlotIdx, SlotValue, Taint)]>,
    pub(super) checkpoint: ValueStoreCheckpointV1,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Wire {
    pub(super) body: Body,
    pub(super) digest: WorkflowDigest,
}

impl Body {
    pub(super) fn digest(&self) -> Result<WorkflowDigest, JournalError> {
        let bytes = postcard::to_allocvec(self).map_err(JournalError::PostcardEncodeFailed)?;
        Ok(WorkflowDigest::from_bytes(blake3::derive_key(
            DOMAIN, &bytes,
        )))
    }
}

impl Wire {
    pub(super) fn validate_integrity(&self) -> Result<(), JournalError> {
        if self.body.version != VERSION {
            return Err(OwnedInputError::UnsupportedVersion {
                version: self.body.version,
            }
            .into());
        }
        if !crate::input_projection::intact(
            self.body.version == VERSION,
            self.body.digest()? == self.digest,
        ) {
            return Err(OwnedInputError::DigestMismatch.into());
        }
        Ok(())
    }
}

impl EnforceKindParity for Wire {
    fn decode_payload<'a>(
        envelope: &RecordEnvelope,
        payload: &'a [u8],
    ) -> Result<(Self, &'a [u8]), JournalError> {
        if envelope.record_kind != RecordKind::RunOwnedInputs.id() {
            return Err(JournalError::RecordKindPayloadMismatch {
                envelope_kind: envelope.record_kind,
                payload_kind: RecordKind::RunOwnedInputs.id(),
            });
        }
        let (version, _): (u16, _) =
            postcard::take_from_bytes(payload).map_err(JournalError::PostcardDecodeFailed)?;
        if version != VERSION {
            return Err(OwnedInputError::UnsupportedVersion { version }.into());
        }
        postcard::take_from_bytes(payload).map_err(JournalError::PostcardDecodeFailed)
    }

    fn enforce_kind_parity(envelope: &RecordEnvelope, value: &Self) -> Result<(), JournalError> {
        if !crate::input_projection::owner_matches(envelope.sequence, value.body.run.get()) {
            return Err(OwnedInputError::IdentityMismatch.into());
        }
        value.validate_integrity()
    }
}

#[test]
fn owned_wire_refuses_before_body() -> Result<(), Box<dyn std::error::Error>> {
    let mut envelope = RecordEnvelope {
        magic: crate::constants::MAGIC_INDEX_RECORD,
        schema_version: 1,
        record_kind: RecordKind::RunOwnedInputs.id(),
        sequence: 1,
    };
    for version in 0..=u16::MAX {
        let bytes = postcard::to_allocvec(&version)?;
        let result = Wire::decode_payload(&envelope, &bytes);
        if version == VERSION {
            if !matches!(result, Err(JournalError::PostcardDecodeFailed(_))) {
                return Err("missing body".into());
            }
        } else if !matches!(result, Err(JournalError::OwnedInputs(OwnedInputError::UnsupportedVersion { version: found })) if found == version)
        {
            return Err("wrong version error".into());
        }
    }
    envelope.record_kind = RecordKind::RunInputs.id();
    if !matches!(
        Wire::decode_payload(&envelope, &[]),
        Err(JournalError::RecordKindPayloadMismatch { .. })
    ) {
        return Err("wrong family precedence".into());
    }
    Ok(())
}
