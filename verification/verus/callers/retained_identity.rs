const CALLS: [&str; 2] = ["retained_identity::retained", "require_retained_identity"];
#[path = "crates/vb_storage/src/inputs/owned.rs"]
mod owned {
fn require_retained_identity(
    actual: vb_core::RunId,
    expected: vb_core::RunId,
    artifact: bool,
    mode: super::retained_identity::Read,
) -> Result<(), crate::JournalError> {
    use super::retained_identity::{self, Verdict};
    match retained_identity::retained(actual.get(), expected.get(), artifact, mode) {
        Verdict::WrongRun => Err(crate::JournalError::WrongRun { expected, actual }),
        Verdict::Mismatch => Err(OwnedInputError::IdentityMismatch.into()),
        Verdict::Matched => Ok(()),
    }
}
}
#[path = "crates/vb_storage/src/inputs/owned/record.rs"]
mod record {
impl OwnedRunInputsRecordV1 {
    pub fn decode(
        bytes: &[u8],
        run: RunId,
        artifact: WorkflowDigest,
        source: WorkflowDigest,
        workflow: &CompiledWorkflow,
    ) -> Result<Self, JournalError> {
        crate::keys::run_header_key(run)?;
        let (_, data) = codec::decode_record(bytes, MAGIC_INDEX_RECORD, MAX_RUN_INPUT_BYTES)?;
        let record = Self {
            data: Box::new(data),
        };
        super::require_retained_identity(
            record.run(),
            run,
            record.artifact_digest() == artifact,
            Read::Direct(record.source_digest() == source),
        )?;
        record.validate_workflow(workflow)?;
        Ok(record)
    }
    pub fn decode_without_source(
        bytes: &[u8],
        run: RunId,
        artifact: WorkflowDigest,
        workflow: &CompiledWorkflow,
    ) -> Result<Self, JournalError> {
        crate::keys::run_header_key(run)?;
        let (_, data) = codec::decode_record(bytes, MAGIC_INDEX_RECORD, MAX_RUN_INPUT_BYTES)?;
        let record = Self {
            data: Box::new(data),
        };
        super::require_retained_identity(
            record.run(),
            run,
            record.artifact_digest() == artifact,
            Read::Recovery,
        )?;
        record.validate_workflow(workflow)?;
        Ok(record)
    }
    pub(super) fn decode_admitted(
        bytes: &[u8],
        run: RunId,
        artifact: WorkflowDigest,
        workflow: &CompiledWorkflow,
        admission: &JournalEvent,
    ) -> Result<Self, JournalError> {
        crate::keys::run_header_key(run)?;
        let (_, data) = codec::decode_record(bytes, MAGIC_INDEX_RECORD, MAX_RUN_INPUT_BYTES)?;
        let record = Self {
            data: Box::new(data),
        };
        super::require_retained_identity(
            record.run(),
            run,
            record.artifact_digest() == artifact,
            Read::Admitted,
        )?;
        record.validate_admission(admission)?;
        record.validate_workflow(workflow)?;
        Ok(record)
    }
}
}
#[path = "crates/vb_storage/src/inputs/owned/retained.rs"]
mod retained {
fn scalar(
    bytes: &[u8],
    run: RunId,
    artifact: WorkflowDigest,
    source: WorkflowDigest,
    workflow: &CompiledWorkflow,
) -> Result<RetainedRunInputs, JournalError> {
    let (_, record): (_, RunInputsRecord) =
        codec::decode_record(bytes, MAGIC_INDEX_RECORD, MAX_RUN_INPUT_BYTES)?;
    super::require_retained_identity(
        record.run(),
        run,
        record.artifact_digest() == artifact,
        Read::Direct(record.source_digest() == source),
    )?;
    record.validate_workflow(workflow)?;
    Ok(RetainedRunInputs::Scalar(record))
}
fn scalar_for_recovery(
    bytes: &[u8],
    run: RunId,
    artifact: WorkflowDigest,
    workflow: &CompiledWorkflow,
) -> Result<RetainedRunInputs, JournalError> {
    let (_, record): (_, RunInputsRecord) =
        codec::decode_record(bytes, MAGIC_INDEX_RECORD, MAX_RUN_INPUT_BYTES)?;
    super::require_retained_identity(
        record.run(),
        run,
        record.artifact_digest() == artifact,
        Read::Recovery,
    )?;
    record.validate_workflow(workflow)?;
    Ok(RetainedRunInputs::Scalar(record))
}
impl FjallJournal {
    pub fn admitted_run_inputs(
        &self,
        run: RunId,
        artifact: WorkflowDigest,
        workflow: &CompiledWorkflow,
        admission: &crate::JournalEvent,
    ) -> Result<Option<RetainedRunInputs>, JournalError> {
        let key = crate::keys::run_header_key(run)?;
        let Some(bytes) = self.run_inputs.get(key)? else {
            return Ok(None);
        };
        let header = codec::decode_record_header(&bytes, MAGIC_INDEX_RECORD, MAX_RUN_INPUT_BYTES)?;
        let record = match RecordKind::from_id(header.record_kind) {
            Some(RecordKind::RunOwnedInputs) => {
                RetainedRunInputs::Owned(OwnedRunInputsRecordV1::decode_admitted(
                    &bytes, run, artifact, workflow, admission,
                )?)
            }
            Some(RecordKind::RunInputs) => {
                let (_, record): (_, RunInputsRecord) =
                    codec::decode_record(&bytes, MAGIC_INDEX_RECORD, MAX_RUN_INPUT_BYTES)?;
                super::require_retained_identity(
                    record.run(),
                    run,
                    record.artifact_digest() == artifact,
                    Read::Admitted,
                )?;
                record.validate_admission(admission)?;
                record.validate_workflow(workflow)?;
                RetainedRunInputs::Scalar(record)
            }
            _ => {
                return Err(JournalError::RecordKindPayloadMismatch {
                    envelope_kind: header.record_kind,
                    payload_kind: RecordKind::RunOwnedInputs.id(),
                });
            }
        };
        if let RetainedRunInputs::Owned(record) = &record {
            self.workflow_source(record.source_digest())?
                .ok_or(super::OwnedInputError::IdentityMismatch)?;
        }
        Ok(Some(record))
    }
}
}
#[path = "crates/vb_storage/src/inputs/owned/record.rs"]
mod endpoint_new {
impl OwnedRunInputsRecordV1 {
    pub fn new(
        run: RunId,
        artifact: WorkflowDigest,
        source: WorkflowDigest,
        bundle: &OwnedRootBundle,
        workflow: &CompiledWorkflow,
    ) -> Result<Self, JournalError> {
        crate::keys::run_header_key(run)?;
        if !bundle.matches_workflow(workflow) {
            return Err(OwnedInputError::ProjectionMismatch.into());
        }
        let body = Body {
            version: VERSION,
            run,
            artifact,
            workflow: bundle.digest(),
            source,
            slots: bundle.frame_slot_count(),
            inputs: bundle.input_slots().to_vec().into_boxed_slice(),
            resources: *bundle.resource_contract(),
            roots: bundle.roots().to_vec().into_boxed_slice(),
            checkpoint: bundle.checkpoint().clone(),
        };
        let digest = body.digest()?;
        let record = Self {
            data: Box::new(Wire { body, digest }),
        };
        record.validate_encoded_size()?;
        Ok(record)
    }
}
}
#[path = "crates/vb_storage/src/inputs/owned/retained.rs"]
mod endpoint_decode_for_recovery {
fn decode_for_recovery(
    bytes: &[u8],
    run: RunId,
    artifact: WorkflowDigest,
    workflow: &CompiledWorkflow,
) -> Result<RetainedRunInputs, JournalError> {
    let header = codec::decode_record_header(bytes, MAGIC_INDEX_RECORD, MAX_RUN_INPUT_BYTES)?;
    match RecordKind::from_id(header.record_kind) {
        Some(RecordKind::RunOwnedInputs) => {
            OwnedRunInputsRecordV1::decode_without_source(bytes, run, artifact, workflow)
                .map(RetainedRunInputs::Owned)
        }
        Some(RecordKind::RunInputs) => scalar_for_recovery(bytes, run, artifact, workflow),
        _ => Err(JournalError::RecordKindPayloadMismatch {
            envelope_kind: header.record_kind,
            payload_kind: RecordKind::RunOwnedInputs.id(),
        }),
    }
}
}
#[path = "crates/vb_storage/src/inputs/owned/retained.rs"]
mod endpoint_owned_run_inputs {
impl FjallJournal {
    pub fn owned_run_inputs(
        &self,
        run: RunId,
        artifact: WorkflowDigest,
        source: WorkflowDigest,
        workflow: &CompiledWorkflow,
    ) -> Result<Option<OwnedRunInputsRecordV1>, JournalError> {
        match self.retained_run_inputs(run, artifact, source, workflow)? {
            Some(RetainedRunInputs::Owned(record)) => Ok(Some(record)),
            None => Ok(None),
            Some(RetainedRunInputs::Scalar(_)) => Err(JournalError::RecordKindPayloadMismatch {
                envelope_kind: RecordKind::RunInputs.id(),
                payload_kind: RecordKind::RunOwnedInputs.id(),
            }),
        }
    }
}
}
