#![forbid(unsafe_code)]
//! Enveloped index values shared by every index writer and reader.
//!
//! Index keys carry the identifiers; the value repeats them inside a
//! `RecordKind::IndexUpdate` envelope so a read can reject a corrupted or
//! misfiled value. Pre-envelope databases hold empty markers, which readers
//! report as absent records rather than as corruption.

use crate::codec::{EnforceKindParity, decode_record, encode_record};
use crate::constants::{KEYSPACE_INDEX_ACTION, KEYSPACE_INDEX_STATUS, KEYSPACE_INDEX_WORKFLOW};
use crate::constants::{MAGIC_INDEX_RECORD, MAX_INDEX_RECORD_BYTES};
use crate::error::JournalError;
use crate::records::{IndexActionRecord, IndexStatusRecord, IndexWorkflowRecord, RecordKind};
use crate::types::IndexStatusState;
use serde::{Serialize, de::DeserializeOwned};
use vb_core::{ActionId, RunId, WorkflowId};

fn encode<T: Serialize>(run: RunId, payload: &T) -> Result<Vec<u8>, JournalError> {
    encode_record(
        MAGIC_INDEX_RECORD,
        RecordKind::IndexUpdate,
        run.get(),
        payload,
        MAX_INDEX_RECORD_BYTES,
    )
}

fn decode<T: DeserializeOwned + EnforceKindParity>(
    bytes: &[u8],
    run: RunId,
) -> Result<T, JournalError> {
    let (envelope, record) = decode_record::<T>(bytes, MAGIC_INDEX_RECORD, MAX_INDEX_RECORD_BYTES)?;
    if envelope.record_kind != RecordKind::IndexUpdate.id() {
        return Err(JournalError::RecordKindFamilyMismatch {
            magic: envelope.magic,
            kind: envelope.record_kind,
        });
    }
    if envelope.sequence != run.get() {
        return Err(JournalError::WrongRun {
            expected: run,
            actual: RunId::new(envelope.sequence),
        });
    }
    Ok(record)
}

const fn mismatch(keyspace: &'static str, field: &'static str) -> JournalError {
    JournalError::IndexRecordKeyMismatch { keyspace, field }
}

pub(crate) fn status_value(state: IndexStatusState, run: RunId) -> Result<Vec<u8>, JournalError> {
    encode(
        run,
        &IndexStatusRecord {
            run_id: run,
            state: state.to_u8_checked()?,
        },
    )
}

pub(crate) fn workflow_value(workflow: WorkflowId, run: RunId) -> Result<Vec<u8>, JournalError> {
    encode(
        run,
        &IndexWorkflowRecord {
            workflow_id: workflow,
            run_id: run,
        },
    )
}

pub(crate) fn action_value(action: ActionId, run: RunId) -> Result<Vec<u8>, JournalError> {
    encode(
        run,
        &IndexActionRecord {
            action_id: action,
            run_id: run,
        },
    )
}

pub(crate) fn read_status(
    bytes: &[u8],
    state: IndexStatusState,
    run: RunId,
) -> Result<IndexStatusRecord, JournalError> {
    let record = decode::<IndexStatusRecord>(bytes, run)?;
    if record.run_id != run {
        return Err(mismatch(KEYSPACE_INDEX_STATUS, "run_id"));
    }
    if record.state != state.to_u8_checked()? {
        return Err(mismatch(KEYSPACE_INDEX_STATUS, "state"));
    }
    Ok(record)
}

pub(crate) fn read_workflow(
    bytes: &[u8],
    workflow: WorkflowId,
    run: RunId,
) -> Result<IndexWorkflowRecord, JournalError> {
    let record = decode::<IndexWorkflowRecord>(bytes, run)?;
    if record.run_id != run {
        return Err(mismatch(KEYSPACE_INDEX_WORKFLOW, "run_id"));
    }
    if record.workflow_id != workflow {
        return Err(mismatch(KEYSPACE_INDEX_WORKFLOW, "workflow_id"));
    }
    Ok(record)
}

pub(crate) fn read_action(
    bytes: &[u8],
    action: ActionId,
    run: RunId,
) -> Result<IndexActionRecord, JournalError> {
    let record = decode::<IndexActionRecord>(bytes, run)?;
    if record.run_id != run {
        return Err(mismatch(KEYSPACE_INDEX_ACTION, "run_id"));
    }
    if record.action_id != action {
        return Err(mismatch(KEYSPACE_INDEX_ACTION, "action_id"));
    }
    Ok(record)
}
