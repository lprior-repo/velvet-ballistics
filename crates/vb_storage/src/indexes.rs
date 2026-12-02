// crates/vb_storage/src/indexes.rs — index read path

use crate::codec::decode_record;
use crate::constants::{MAGIC_INDEX_RECORD, MAX_PAYLOAD_BYTES};
use crate::error::JournalError;
use crate::journal::FjallJournal;
use crate::keys::{index_action_key, index_status_key, index_workflow_key};
use crate::records::{IndexActionRecord, IndexStatusRecord, IndexWorkflowRecord, RecordKind};
use crate::types::IndexStatusState;
use vb_core::{ActionId, RunId, StepIdx, WorkflowId};

impl FjallJournal {
    /// Reads and validates an enveloped status index record.
    pub fn get_status_index_record(
        &self,
        state: IndexStatusState,
        timestamp: u64,
        run: RunId,
    ) -> Result<Option<IndexStatusRecord>, JournalError> {
        let key = index_status_key(state, timestamp, run)?;
        match self.index_status.get(key.as_slice())? {
            None => Ok(None),
            Some(value) if value.is_empty() => Ok(None),
            Some(value) => {
                let (envelope, record) = decode_record::<IndexStatusRecord>(
                    &value,
                    MAGIC_INDEX_RECORD,
                    MAX_PAYLOAD_BYTES,
                )?;
                if envelope.magic != MAGIC_INDEX_RECORD {
                    return Err(JournalError::BadMagic {
                        found: envelope.magic,
                    });
                }
                if envelope.record_kind != RecordKind::IndexUpdate.id() {
                    return Err(JournalError::RecordKindFamilyMismatch {
                        magic: envelope.magic,
                        kind: envelope.record_kind,
                    });
                }
                if record.run_id != run {
                    return Err(JournalError::WrongRun {
                        expected: run,
                        actual: record.run_id,
                    });
                }
                let key_state = state.to_u8_checked()?;
                if record.state != key_state {
                    return Err(JournalError::IndexStatusPayloadMismatch {
                        run,
                        key_state,
                        payload_state: record.state,
                    });
                }
                Ok(Some(record))
            }
        }
    }

    /// Reads and validates an enveloped workflow index record.
    pub fn get_workflow_index_record(
        &self,
        workflow: WorkflowId,
        run: RunId,
    ) -> Result<Option<IndexWorkflowRecord>, JournalError> {
        let key = index_workflow_key(workflow, run)?;
        match self.index_workflow.get(key.as_slice())? {
            None => Ok(None),
            Some(value) if value.is_empty() => Ok(None),
            Some(value) => {
                let (envelope, record) = decode_record::<IndexWorkflowRecord>(
                    &value,
                    MAGIC_INDEX_RECORD,
                    MAX_PAYLOAD_BYTES,
                )?;
                if envelope.magic != MAGIC_INDEX_RECORD {
                    return Err(JournalError::BadMagic {
                        found: envelope.magic,
                    });
                }
                if envelope.record_kind != RecordKind::IndexUpdate.id() {
                    return Err(JournalError::RecordKindFamilyMismatch {
                        magic: envelope.magic,
                        kind: envelope.record_kind,
                    });
                }
                if record.run_id != run {
                    return Err(JournalError::IndexWorkflowRunMismatch {
                        key_run: run,
                        payload_run: record.run_id,
                    });
                }
                if record.workflow_id != workflow {
                    return Err(JournalError::IndexWorkflowIdMismatch {
                        key_workflow: workflow,
                        payload_workflow: record.workflow_id,
                    });
                }
                Ok(Some(record))
            }
        }
    }

    /// Reads and validates an enveloped action index record.
    pub fn get_action_index_record(
        &self,
        action: ActionId,
        run: RunId,
        step: StepIdx,
    ) -> Result<Option<IndexActionRecord>, JournalError> {
        let key = index_action_key(action, run, step)?;
        match self.index_action.get(key.as_slice())? {
            None => Ok(None),
            Some(value) if value.is_empty() => Ok(None),
            Some(value) => {
                let (envelope, record) = decode_record::<IndexActionRecord>(
                    &value,
                    MAGIC_INDEX_RECORD,
                    MAX_PAYLOAD_BYTES,
                )?;
                if envelope.magic != MAGIC_INDEX_RECORD {
                    return Err(JournalError::BadMagic {
                        found: envelope.magic,
                    });
                }
                if envelope.record_kind != RecordKind::IndexUpdate.id() {
                    return Err(JournalError::RecordKindFamilyMismatch {
                        magic: envelope.magic,
                        kind: envelope.record_kind,
                    });
                }
                if record.run_id != run {
                    return Err(JournalError::IndexActionRunMismatch {
                        key_run: run,
                        payload_run: record.run_id,
                    });
                }
                if record.action_id != action {
                    return Err(JournalError::IndexActionIdMismatch {
                        key_action: action,
                        payload_action: record.action_id,
                    });
                }
                Ok(Some(record))
            }
        }
    }

    /// Removes an action index record. Idempotent.
    pub fn delete_action_index(
        &self,
        action: ActionId,
        run: RunId,
        step: StepIdx,
    ) -> Result<(), JournalError> {
        let key = index_action_key(action, run, step)?;
        self.index_action.remove(key.as_slice())?;
        Ok(())
    }
}
