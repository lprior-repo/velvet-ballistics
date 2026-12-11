#![forbid(unsafe_code)]
use crate::batch::types::JournalWriteBatch;
use crate::error::JournalError;
use crate::index_records;
use crate::keys::{index_action_key, index_status_key, index_workflow_key};

impl<'j> JournalWriteBatch<'j> {
    /// Inserts a status index marker into the batch.
    ///
    /// Mirrors the abort-flag contract of [`Self::put_workflow_source`]
    /// and [`Self::put_blob`]: every fallible step sets
    /// `self.aborted = true` before propagating the typed error, so a
    /// subsequent `commit()` cannot persist a partial batch.
    pub fn put_status_index(
        &mut self,
        state: crate::types::IndexStatusState,
        timestamp: u64,
        run: vb_core::RunId,
    ) -> Result<(), JournalError> {
        let key = match index_status_key(state, timestamp, run) {
            Ok(k) => k,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        let value = match index_records::status_value(state, run) {
            Ok(v) => v,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        self.inner.insert(&self.journal.index_status, key, value);
        Ok(())
    }

    /// Inserts a workflow index marker into the batch.
    ///
    /// Mirrors the abort-flag contract of [`Self::put_workflow_source`]
    /// and [`Self::put_blob`]: every fallible step sets
    /// `self.aborted = true` before propagating the typed error, so a
    /// subsequent `commit()` cannot persist a partial batch.
    pub fn put_workflow_index(
        &mut self,
        workflow: vb_core::WorkflowId,
        run: vb_core::RunId,
    ) -> Result<(), JournalError> {
        let key = match index_workflow_key(workflow, run) {
            Ok(k) => k,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        let value = match index_records::workflow_value(workflow, run) {
            Ok(v) => v,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        self.inner.insert(&self.journal.index_workflow, key, value);
        Ok(())
    }

    /// Inserts an action index marker into the batch.
    ///
    /// Mirrors the abort-flag contract of [`Self::put_workflow_source`]
    /// and [`Self::put_blob`]: every fallible step sets
    /// `self.aborted = true` before propagating the typed error, so a
    /// subsequent `commit()` cannot persist a partial batch.
    pub fn put_action_index(
        &mut self,
        action: vb_core::ActionId,
        run: vb_core::RunId,
        step: vb_core::StepIdx,
    ) -> Result<(), JournalError> {
        let key = match index_action_key(action, run, step) {
            Ok(k) => k,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        let value = match index_records::action_value(action, run) {
            Ok(v) => v,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        self.inner.insert(&self.journal.index_action, key, value);
        Ok(())
    }

    /// Stages a tombstone for the action index marker into the batch.
    ///
    /// The tombstone is part of the same atomic batch as the surrounding
    /// event writes; a successful `commit()` removes the index entry
    /// exactly when the corresponding terminal event (completion,
    /// failure, or abandonment) becomes durable.
    ///
    /// Mirrors the abort-flag contract of [`Self::put_action_index`]: a key
    /// construction failure sets `self.aborted = true` before propagating the
    /// typed error, so a subsequent `commit()` cannot persist a partial batch.
    pub fn delete_action_index(
        &mut self,
        action: vb_core::ActionId,
        run: vb_core::RunId,
        step: vb_core::StepIdx,
    ) -> Result<(), JournalError> {
        let key = match index_action_key(action, run, step) {
            Ok(k) => k,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        self.inner.remove(&self.journal.index_action, key);
        Ok(())
    }
}
