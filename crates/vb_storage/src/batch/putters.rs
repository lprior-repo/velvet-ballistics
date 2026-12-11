#![forbid(unsafe_code)]
mod index;
#[cfg(test)]
mod snapshot;
use super::types::JournalWriteBatch;
use crate::codec::encode_record;
use crate::constants::{
    MAGIC_BLOB, MAGIC_COMPILED_ARTIFACT, MAGIC_INDEX_RECORD, MAGIC_WORKFLOW_SOURCE, MAX_BLOB_BYTES,
    MAX_COMPILED_IR_BYTES, MAX_RUN_HEADER_BYTES, MAX_WORKFLOW_SOURCE_BYTES,
};
use crate::error::JournalError;
use crate::keys::{blob_key, compiled_ir_key, run_header_key, workflow_source_key};
use crate::records::{
    BlobRecord, CompiledIrRecord, RecordKind, RunHeaderRecord, WorkflowSourceRecord,
};

impl<'j> JournalWriteBatch<'j> {
    /// Inserts a workflow source record, verifying digest before staging.
    pub fn put_workflow_source(
        &mut self,
        record: &WorkflowSourceRecord,
    ) -> Result<(), JournalError> {
        if let Err(e) =
            crate::journal::verify_content_digest(&record.source, &record.digest.as_bytes())
        {
            self.aborted = true;
            return Err(e);
        }
        let key = match workflow_source_key(record.digest.as_bytes()) {
            Ok(k) => k,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        let value = match encode_record(
            MAGIC_WORKFLOW_SOURCE,
            RecordKind::WorkflowSource,
            0,
            record,
            MAX_WORKFLOW_SOURCE_BYTES,
        ) {
            Ok(v) => v,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        self.inner.insert(&self.journal.workflow_source, key, value);
        Ok(())
    }

    /// Inserts a compiled IR record into the batch.
    ///
    /// The IR bytes are verified against the claimed digest before staging
    /// so a forged `CompiledIrRecord { digest, ir }` cannot be persisted
    /// under the digest key (master §18 invariant 8: digest↔content binding).
    /// Mirrors the abort-flag contract of [`Self::put_workflow_source`]
    /// and [`Self::put_blob`]: every fallible step sets
    /// `self.aborted = true` before propagating the typed error.
    pub fn put_compiled_ir(&mut self, record: &CompiledIrRecord) -> Result<(), JournalError> {
        if let Err(e) = crate::journal::verify_compiled_ir_record_digest(record) {
            self.aborted = true;
            return Err(e);
        }
        let key = match compiled_ir_key(record.digest.as_bytes()) {
            Ok(k) => k,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        let value = match encode_record(
            MAGIC_COMPILED_ARTIFACT,
            RecordKind::CompiledIr,
            0,
            record,
            MAX_COMPILED_IR_BYTES,
        ) {
            Ok(v) => v,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        self.inner.insert(&self.journal.compiled_ir, key, value);
        Ok(())
    }

    /// Inserts a run header record into the batch.
    ///
    /// Mirrors the abort-flag contract of [`Self::put_workflow_source`]
    /// and [`Self::put_blob`]: every fallible step sets
    /// `self.aborted = true` before propagating the typed error, so a
    /// subsequent `commit()` cannot persist a partial batch.
    pub fn put_run_header(&mut self, record: &RunHeaderRecord) -> Result<(), JournalError> {
        let key = match run_header_key(record.run) {
            Ok(k) => k,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        let value = match encode_record(
            MAGIC_INDEX_RECORD,
            RecordKind::RunHeader,
            record.run.get(),
            record,
            MAX_RUN_HEADER_BYTES,
        ) {
            Ok(v) => v,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        self.inner.insert(&self.journal.run_header, key, value);
        Ok(())
    }

    /// Inserts a blob record into the batch.
    ///
    /// The blob bytes are verified against the claimed digest before staging.
    pub fn put_blob(&mut self, record: &BlobRecord) -> Result<(), JournalError> {
        if let Err(e) = crate::journal::verify_content_digest(&record.bytes, &record.digest) {
            self.aborted = true;
            return Err(e);
        }
        let key = match blob_key(record.digest) {
            Ok(k) => k,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        let value = match encode_record(MAGIC_BLOB, RecordKind::Blob, 0, record, MAX_BLOB_BYTES) {
            Ok(v) => v,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        self.inner.insert(&self.journal.blob, key, value);
        Ok(())
    }
}

#[cfg(test)]
mod delete_action_index_tests {
    use super::JournalWriteBatch;
    use crate::{
        constants::DIGEST_BYTES, error::JournalError, journal::FjallJournal,
        records::RunHeaderRecord,
    };
    use vb_core::{ActionId, RunId, StepIdx, WorkflowDigest, WorkflowId};

    #[test]
    fn delete_action_index_invalid_run_id_aborts_batch_and_blocks_commit() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| format!("tempdir failed: {e}"))?;
        let journal =
            FjallJournal::open(dir.path(), None).map_err(|e| format!("open failed: {e}"))?;
        let valid_run = RunId::new(10);
        let header = RunHeaderRecord {
            run: valid_run,
            workflow_id: WorkflowId::new(1),
            compiled_digest: WorkflowDigest::from_bytes([0xCD; DIGEST_BYTES]),
            status: 1,
            accepted_at_ms: 1_000,
        };

        let mut batch = JournalWriteBatch::new(&journal);
        batch
            .put_run_header(&header)
            .map_err(|e| format!("put_run_header failed: {e}"))?;

        let err = batch.delete_action_index(ActionId::new(1), RunId::new(0), StepIdx::new(0));
        if !matches!(
            err,
            Err(JournalError::InvalidRunId { run }) if run == RunId::new(0)
        ) {
            return Err(format!("expected InvalidRunId(0), got {err:?}"));
        }
        if !batch.is_aborted() {
            return Err(String::from("failed delete_action_index must abort batch"));
        }
        if batch.len() != 0 {
            return Err(format!(
                "aborted batch must report len 0, got {}",
                batch.len()
            ));
        }

        let commit_res = batch.commit();
        if !matches!(commit_res, Err(JournalError::BatchAborted)) {
            return Err(format!("expected BatchAborted, got {commit_res:?}"));
        }

        let stored = journal
            .run_header(valid_run)
            .map_err(|e| format!("run_header read failed: {e}"))?;
        if stored.is_some() {
            return Err(String::from(
                "previously staged header must not persist after aborted delete_action_index",
            ));
        }
        Ok(())
    }
}
