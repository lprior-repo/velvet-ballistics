use super::OwnedRunInputsRecordV1;
use crate::constants::{MAGIC_INDEX_RECORD, MAX_RUN_INPUT_BYTES};
use crate::inputs::retained_identity::Read;
use crate::{FjallJournal, JournalError, RecordKind, RunInputsRecord, codec};
use vb_core::{CompiledWorkflow, RunId, WorkflowDigest};

#[derive(Debug)]
pub enum RetainedRunInputs {
    Scalar(RunInputsRecord),
    Owned(OwnedRunInputsRecordV1),
}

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

fn decode(
    bytes: &[u8],
    run: RunId,
    artifact: WorkflowDigest,
    source: WorkflowDigest,
    workflow: &CompiledWorkflow,
) -> Result<RetainedRunInputs, JournalError> {
    let header = codec::decode_record_header(bytes, MAGIC_INDEX_RECORD, MAX_RUN_INPUT_BYTES)?;
    match RecordKind::from_id(header.record_kind) {
        Some(RecordKind::RunOwnedInputs) => {
            OwnedRunInputsRecordV1::decode(bytes, run, artifact, source, workflow)
                .map(RetainedRunInputs::Owned)
        }
        Some(RecordKind::RunInputs) => scalar(bytes, run, artifact, source, workflow),
        _ => Err(JournalError::RecordKindPayloadMismatch {
            envelope_kind: header.record_kind,
            payload_kind: RecordKind::RunOwnedInputs.id(),
        }),
    }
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

/// The artifact that stored inputs of either kind name. The record must be this run's.
fn named_artifact(bytes: &[u8], run: RunId) -> Result<WorkflowDigest, JournalError> {
    let header = codec::decode_record_header(bytes, MAGIC_INDEX_RECORD, MAX_RUN_INPUT_BYTES)?;
    let (owner, artifact) = if header.record_kind == RecordKind::RunOwnedInputs.id() {
        let (_, record): (_, super::wire::Wire) =
            codec::decode_record(bytes, MAGIC_INDEX_RECORD, MAX_RUN_INPUT_BYTES)?;
        (record.body.run, record.body.artifact)
    } else {
        let (_, record): (_, RunInputsRecord) =
            codec::decode_record(bytes, MAGIC_INDEX_RECORD, MAX_RUN_INPUT_BYTES)?;
        (record.run(), record.artifact_digest())
    };
    if crate::index_identity::same_owner(owner.get(), run.get()) {
        return Ok(artifact);
    }
    Err(JournalError::WrongRun {
        expected: run,
        actual: owner,
    })
}

impl FjallJournal {
    /// The accepted artifact of a run, as its stored inputs name it.
    pub(crate) fn run_artifact_digest(
        &self,
        run: RunId,
    ) -> Result<Option<WorkflowDigest>, JournalError> {
        let key = crate::keys::run_header_key(run)?;
        self.run_inputs
            .get(key)?
            .map(|bytes| named_artifact(&bytes, run))
            .transpose()
    }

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

    pub fn retained_run_inputs(
        &self,
        run: RunId,
        artifact: WorkflowDigest,
        source: WorkflowDigest,
        workflow: &CompiledWorkflow,
    ) -> Result<Option<RetainedRunInputs>, JournalError> {
        let key = crate::keys::run_header_key(run)?;
        let Some(bytes) = self.run_inputs.get(key)? else {
            return Ok(None);
        };
        decode(&bytes, run, artifact, source, workflow).map(Some)
    }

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

    pub fn retained_run_inputs_for_recovery(
        &self,
        run: RunId,
        artifact: WorkflowDigest,
        workflow: &CompiledWorkflow,
    ) -> Result<Option<RetainedRunInputs>, JournalError> {
        let key = crate::keys::run_header_key(run)?;
        let Some(bytes) = self.run_inputs.get(key)? else {
            return Ok(None);
        };
        decode_for_recovery(&bytes, run, artifact, workflow).map(Some)
    }
}
