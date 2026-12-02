// crates/vb_storage/src/index_writers.rs — index write path

use crate::codec::encode_record;
use crate::constants::{MAGIC_INDEX_RECORD, MAX_PAYLOAD_BYTES};
use crate::error::JournalError;
use crate::journal::FjallJournal;
use crate::keys::{index_action_key, index_status_key, index_workflow_key};
use crate::records::{IndexActionRecord, IndexStatusRecord, IndexWorkflowRecord, RecordKind};
use crate::types::IndexStatusState;
use vb_core::{ActionId, RunId, StepIdx, WorkflowId};

impl FjallJournal {
    /// Writes an enveloped status index record.
    pub fn put_status_index(
        &self,
        state: IndexStatusState,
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

    /// Writes an enveloped workflow index record.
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

    /// Writes an enveloped action index record.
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
}
