#![forbid(unsafe_code)]
//! Index storage operations.
//!
//! Provides storage of status, workflow, and action index markers
//! as enveloped records with CRC protection and schema versioning.

use crate::{
    codec::{decode_record, encode_record},
    constants::{MAGIC_INDEX_RECORD, MAX_PAYLOAD_BYTES},
    error::JournalError,
    keys::{index_action_key, index_status_key, index_workflow_key},
    records::{IndexActionRecord, IndexStatusRecord, IndexWorkflowRecord, RecordKind},
};

use crate::journal::FjallJournal;
use vb_core::{ActionId, RunId, StepIdx, WorkflowId};

impl FjallJournal {
    /// Inserts an enveloped status index record.
    ///
    /// The record carries CRC protection, schema version, and typed
    /// payload validation. The payload redundantly carries the run ID
    /// and state for corruption detection.
    pub fn put_status_index(
        &self,
        state: crate::types::IndexStatusState,
        timestamp: u64,
        run: RunId,
    ) -> Result<(), JournalError> {
        let key = index_status_key(state, timestamp, run)?;
        let payload = IndexStatusRecord {
            run_id: run,
            state: state.to_u8_checked()?,
        };
        let value = encode_record(
            MAGIC_INDEX_RECORD,
            RecordKind::IndexUpdate,
            run.get(),
            &payload,
            MAX_PAYLOAD_BYTES,
        )?;
        self.index_status.insert(key.to_vec(), value)?;
        Ok(())
    }

    /// Inserts an enveloped workflow index record.
    ///
    /// The record carries CRC protection, schema version, and typed
    /// payload validation. The payload redundantly carries the workflow
    /// ID and run ID for corruption detection.
    pub fn put_workflow_index(&self, workflow: WorkflowId, run: RunId) -> Result<(), JournalError> {
        let key = index_workflow_key(workflow, run)?;
        let payload = IndexWorkflowRecord {
            workflow_id: workflow,
            run_id: run,
        };
        let value = encode_record(
            MAGIC_INDEX_RECORD,
            RecordKind::IndexUpdate,
            run.get(),
            &payload,
            MAX_PAYLOAD_BYTES,
        )?;
        self.index_workflow.insert(key.to_vec(), value)?;
        Ok(())
    }

    /// Inserts an enveloped pending action index record.
    ///
    /// The record carries CRC protection, schema version, and typed
    /// payload validation. The payload redundantly carries the action
    /// ID and run ID for corruption detection.
    pub fn put_action_index(
        &self,
        action: ActionId,
        run: RunId,
        step: StepIdx,
    ) -> Result<(), JournalError> {
        let key = index_action_key(action, run, step)?;
        let payload = IndexActionRecord {
            action_id: action,
            run_id: run,
        };
        let value = encode_record(
            MAGIC_INDEX_RECORD,
            RecordKind::IndexUpdate,
            run.get(),
            &payload,
            MAX_PAYLOAD_BYTES,
        )?;
        self.index_action.insert(key.to_vec(), value)?;
        Ok(())
    }

    /// Removes the pending action index marker for the given triple.
    ///
    /// Idempotent: removing a non-existent key is a no-op (Fjall returns
    /// `Ok(())` for absent keys). Used to clear the index when an action
    /// reaches a terminal state (completed, failed, abandoned) so the
    /// runtime journal path leaves the `index_action` keyspace
    /// consistent with the durable event log.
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

    /// Reads and validates an enveloped status index record.
    ///
    /// Returns the decoded payload with CRC, magic, schema version,
    /// and kind validated. Returns `None` if the key does not exist
    /// or the value is a legacy empty marker.
    pub fn get_status_index_record(
        &self,
        state: crate::types::IndexStatusState,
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
                Ok(Some(record))
            }
        }
    }

    /// Reads and validates an enveloped workflow index record.
    ///
    /// Returns the decoded payload with CRC, magic, schema version,
    /// and kind validated. Returns `None` if the key does not exist
    /// or the value is a legacy empty marker.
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
                Ok(Some(record))
            }
        }
    }

    /// Reads and validates an enveloped action index record.
    ///
    /// Returns the decoded payload with CRC, magic, schema version,
    /// and kind validated. Returns `None` if the key does not exist
    /// or the value is a legacy empty marker.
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
                Ok(Some(record))
            }
        }
    }
}
