#![forbid(unsafe_code)]

use crate::{
    error::JournalError,
    index_records,
    keys::{index_action_key, index_status_key, index_workflow_key},
    records::{IndexActionRecord, IndexStatusRecord, IndexWorkflowRecord},
};

use crate::journal::FjallJournal;

impl FjallJournal {
    pub fn put_status_index(
        &self,
        state: crate::types::IndexStatusState,
        timestamp: u64,
        run: vb_core::RunId,
    ) -> Result<(), JournalError> {
        let key = index_status_key(state, timestamp, run)?;
        let value = index_records::status_value(state, run)?;
        self.index_status.insert(key.to_vec(), value)?;
        Ok(())
    }

    pub fn put_workflow_index(
        &self,
        workflow: vb_core::WorkflowId,
        run: vb_core::RunId,
    ) -> Result<(), JournalError> {
        let key = index_workflow_key(workflow, run)?;
        let value = index_records::workflow_value(workflow, run)?;
        self.index_workflow.insert(key.to_vec(), value)?;
        Ok(())
    }

    pub fn put_action_index(
        &self,
        action: vb_core::ActionId,
        run: vb_core::RunId,
        step: vb_core::StepIdx,
    ) -> Result<(), JournalError> {
        let key = index_action_key(action, run, step)?;
        let value = index_records::action_value(action, run)?;
        self.index_action.insert(key.to_vec(), value)?;
        Ok(())
    }

    pub fn get_status_index_record(
        &self,
        state: crate::types::IndexStatusState,
        timestamp: u64,
        run: vb_core::RunId,
    ) -> Result<Option<IndexStatusRecord>, JournalError> {
        let key = index_status_key(state, timestamp, run)?;
        match self.index_status.get(key.as_slice())? {
            Some(value) if !value.is_empty() => {
                index_records::read_status(&value, state, run).map(Some)
            }
            _ => Ok(None),
        }
    }

    pub fn get_workflow_index_record(
        &self,
        workflow: vb_core::WorkflowId,
        run: vb_core::RunId,
    ) -> Result<Option<IndexWorkflowRecord>, JournalError> {
        let key = index_workflow_key(workflow, run)?;
        match self.index_workflow.get(key.as_slice())? {
            Some(value) if !value.is_empty() => {
                index_records::read_workflow(&value, workflow, run).map(Some)
            }
            _ => Ok(None),
        }
    }

    pub fn get_action_index_record(
        &self,
        action: vb_core::ActionId,
        run: vb_core::RunId,
        step: vb_core::StepIdx,
    ) -> Result<Option<IndexActionRecord>, JournalError> {
        let key = index_action_key(action, run, step)?;
        match self.index_action.get(key.as_slice())? {
            Some(value) if !value.is_empty() => {
                index_records::read_action(&value, action, run).map(Some)
            }
            _ => Ok(None),
        }
    }

    pub fn delete_action_index(
        &self,
        action: vb_core::ActionId,
        run: vb_core::RunId,
        step: vb_core::StepIdx,
    ) -> Result<(), JournalError> {
        let key = index_action_key(action, run, step)?;
        self.index_action.remove(key.as_slice())?;
        Ok(())
    }
}
