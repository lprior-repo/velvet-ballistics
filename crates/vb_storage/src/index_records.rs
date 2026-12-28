#![forbid(unsafe_code)]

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

use crate::index_identity::{self, Identity};

pub(crate) fn read_status(
    bytes: &[u8],
    state: IndexStatusState,
    run: RunId,
) -> Result<IndexStatusRecord, JournalError> {
    let record = decode::<IndexStatusRecord>(bytes, run)?;
    // Check the owner before the fallible custom-byte conversion.
    if !index_identity::same_owner(record.run_id.get(), run.get()) {
        return Err(mismatch(KEYSPACE_INDEX_STATUS, "run_id"));
    }
    if !index_identity::same_field(u64::from(record.state), u64::from(state.to_u8_checked()?)) {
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
    match index_identity::identify(
        record.run_id.get(),
        run.get(),
        u64::from(record.workflow_id.get()),
        u64::from(workflow.get()),
    ) {
        Identity::WrongRun => Err(mismatch(KEYSPACE_INDEX_WORKFLOW, "run_id")),
        Identity::WrongField => Err(mismatch(KEYSPACE_INDEX_WORKFLOW, "workflow_id")),
        Identity::Exact => Ok(record),
    }
}

pub(crate) fn read_action(
    bytes: &[u8],
    action: ActionId,
    run: RunId,
) -> Result<IndexActionRecord, JournalError> {
    let record = decode::<IndexActionRecord>(bytes, run)?;
    match index_identity::identify(
        record.run_id.get(),
        run.get(),
        u64::from(record.action_id.get()),
        u64::from(action.get()),
    ) {
        Identity::WrongRun => Err(mismatch(KEYSPACE_INDEX_ACTION, "run_id")),
        Identity::WrongField => Err(mismatch(KEYSPACE_INDEX_ACTION, "action_id")),
        Identity::Exact => Ok(record),
    }
}

#[test]
fn index_wire_limits_and_identity() -> Result<(), Box<dyn std::error::Error>> {
    let cap = usize::try_from(MAX_INDEX_RECORD_BYTES)?;
    for n in [0, 1, 126, 127, 128, cap.saturating_sub(2), cap, cap + 1] {
        let payload = vec![42u8; n];
        let reference = postcard::to_allocvec(&payload)?;
        let result = encode(RunId::new(257), &payload);
        if reference.len() > cap {
            if !matches!(result, Err(JournalError::PayloadTooLarge { .. })) {
                return Err("index cap".into());
            }
        } else {
            let bytes = result?;
            let head = crate::codec::decode_record_header(
                &bytes,
                MAGIC_INDEX_RECORD,
                MAX_INDEX_RECORD_BYTES,
            )?;
            if head.sequence != 257
                || head.record_kind != 50
                || bytes.get(crate::constants::RECORD_HEADER_BYTES..) != Some(reference.as_slice())
            {
                return Err("index bytes".into());
            }
        }
    }
    Ok(())
}
