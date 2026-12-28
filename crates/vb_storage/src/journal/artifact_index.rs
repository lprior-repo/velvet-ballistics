#![forbid(unsafe_code)]

use std::collections::{HashMap, HashSet};

use vb_core::WorkflowDigest;

use crate::{
    codec::decode_record,
    constants::{MAGIC_COMPILED_ARTIFACT, MAX_COMPILED_IR_BYTES},
    error::JournalError,
    journal::FjallJournal,
    records::CompiledIrRecord,
};

/// Which artifacts each workflow has. The keys of the table are hashes of the artifacts, so
/// without this every lookup by workflow reads the whole table. It lives in memory only and
/// is made by the first lookup; the process lock keeps other processes from writing.
#[derive(Debug, Default)]
pub(crate) struct ArtifactIndex {
    by_workflow: HashMap<WorkflowDigest, Vec<WorkflowDigest>>,
    /// Artifacts that a writer was about to store. One stays here until its row is seen, so
    /// neither a lookup during the write nor a write that fails can lose it.
    announced: HashSet<WorkflowDigest>,
    table_read: bool,
}

impl ArtifactIndex {
    fn add(&mut self, record: &CompiledIrRecord) -> Result<(), JournalError> {
        let Some(artifact) = super::source::bound_artifact(record, None)? else {
            return Ok(());
        };
        let held = self.by_workflow.entry(artifact.source_digest).or_default();
        if !held.contains(&artifact.digest) {
            held.push(artifact.digest);
        }
        Ok(())
    }
}

impl FjallJournal {
    /// Every writer of the artifact table calls this before its row can be stored.
    pub(crate) fn announce_artifact(&self, digest: WorkflowDigest) -> Result<(), JournalError> {
        let mut index = self
            .artifact_index
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;
        index.announced.insert(digest);
        Ok(())
    }

    pub(super) fn artifacts_of(
        &self,
        workflow: WorkflowDigest,
    ) -> Result<Vec<WorkflowDigest>, JournalError> {
        let mut index = self
            .artifact_index
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;
        if !index.table_read {
            self.read_artifact_table(&mut index)?;
            index.table_read = true;
        }
        self.read_announced(&mut index)?;
        Ok(index
            .by_workflow
            .get(&workflow)
            .cloned()
            .unwrap_or_default())
    }

    fn read_artifact_table(&self, index: &mut ArtifactIndex) -> Result<(), JournalError> {
        for guard in self.compiled_ir.iter() {
            let (key, value) = guard.into_inner()?;
            let digest = super::source::compiled_ir_digest_from_key(key.as_ref())?;
            let (_, record) = decode_record::<CompiledIrRecord>(
                value.as_ref(),
                MAGIC_COMPILED_ARTIFACT,
                MAX_COMPILED_IR_BYTES,
            )?;
            super::source::validate_compiled_ir_read(digest, &record)?;
            index.add(&record)?;
        }
        Ok(())
    }

    fn read_announced(&self, index: &mut ArtifactIndex) -> Result<(), JournalError> {
        let announced: Vec<_> = index.announced.iter().copied().collect();
        for digest in announced {
            if let Some(record) = self.stored_compiled_ir(digest)? {
                index.add(&record)?;
                index.announced.remove(&digest);
            }
        }
        Ok(())
    }
}
