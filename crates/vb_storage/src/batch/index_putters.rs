//! Index keyspace putters: `put_status_index`, `put_workflow_index`,
//! `put_action_index`, `delete_action_index`.
//!
//! Mirrors the abort-flag contract of `putters.rs`: every fallible
//! step sets `self.aborted = true` before propagating the typed error.

use super::types::JournalWriteBatch;
use crate::codec::encode_record;
use crate::constants::{MAGIC_INDEX_RECORD, MAX_PAYLOAD_BYTES};
use crate::error::JournalError;
use crate::keys::{index_action_key, index_status_key, index_workflow_key};
use crate::records::{IndexActionRecord, IndexStatusRecord, IndexWorkflowRecord, RecordKind};
use vb_core::{ActionId, RunId, StepIdx, WorkflowId};

impl<'j> JournalWriteBatch<'j> {
    /// Inserts a status index record (enveloped VBIX envelope) into the batch.
    pub fn put_status_index(
        &mut self,
        state: crate::types::IndexStatusState,
        timestamp: u64,
        run: RunId,
    ) -> Result<(), JournalError> {
        let key = match index_status_key(state, timestamp, run) {
            Ok(k) => k,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        let payload = IndexStatusRecord {
            run_id: run,
            state: state.to_u8_checked()?,
        };
        let value = match encode_record(
            MAGIC_INDEX_RECORD,
            RecordKind::IndexUpdate,
            run.get(),
            &payload,
            MAX_PAYLOAD_BYTES,
        ) {
            Ok(v) => v,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        self.inner.insert(&self.journal.index_status, key, value);
        Ok(())
    }

    /// Inserts a workflow index record (enveloped VBIX envelope) into the batch.
    pub fn put_workflow_index(
        &mut self,
        workflow: WorkflowId,
        run: RunId,
    ) -> Result<(), JournalError> {
        let key = match index_workflow_key(workflow, run) {
            Ok(k) => k,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        let payload = IndexWorkflowRecord {
            workflow_id: workflow,
            run_id: run,
        };
        let value = match encode_record(
            MAGIC_INDEX_RECORD,
            RecordKind::IndexUpdate,
            run.get(),
            &payload,
            MAX_PAYLOAD_BYTES,
        ) {
            Ok(v) => v,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        self.inner.insert(&self.journal.index_workflow, key, value);
        Ok(())
    }

    /// Inserts an action index record (enveloped VBIX envelope) into the batch.
    pub fn put_action_index(
        &mut self,
        action: ActionId,
        run: RunId,
        step: StepIdx,
    ) -> Result<(), JournalError> {
        let key = match index_action_key(action, run, step) {
            Ok(k) => k,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        let payload = IndexActionRecord {
            action_id: action,
            run_id: run,
        };
        let value = match encode_record(
            MAGIC_INDEX_RECORD,
            RecordKind::IndexUpdate,
            run.get(),
            &payload,
            MAX_PAYLOAD_BYTES,
        ) {
            Ok(v) => v,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        self.inner.insert(&self.journal.index_action, key, value);
        Ok(())
    }

    /// Deletes an action index entry from the batch.
    pub fn delete_action_index(
        &mut self,
        action: ActionId,
        run: RunId,
        step: StepIdx,
    ) -> Result<(), JournalError> {
        let key = index_action_key(action, run, step)?;
        self.inner.remove(&self.journal.index_action, key);
        Ok(())
    }
}
