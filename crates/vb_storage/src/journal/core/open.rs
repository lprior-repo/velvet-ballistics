#![forbid(unsafe_code)]
use super::FjallJournal;
use crate::{
    constants::{
        KEYSPACE_ARTIFACT_ACCEPTANCE, KEYSPACE_BLOB, KEYSPACE_COMPILED_IR, KEYSPACE_EMERGENCY_DENY,
        KEYSPACE_INDEX_ACTION, KEYSPACE_INDEX_STATUS, KEYSPACE_INDEX_WORKFLOW, KEYSPACE_RUN_EVENT,
        KEYSPACE_RUN_HEADER, KEYSPACE_RUN_INPUTS, KEYSPACE_RUN_SNAPSHOT, KEYSPACE_WORKFLOW_SOURCE,
    },
    error::JournalError,
    process_lock::ProcessLock,
    types::{FjallConfig, KeyspaceProfile},
};
use std::path::Path;
use std::sync::Mutex;
#[cfg(test)]
use std::sync::atomic::AtomicBool;

impl FjallJournal {
    /// Opens or creates the journal at `path`.
    ///
    /// When `config` is `Some`, the cache size is validated against the
    /// bounds in [`FjallConfig::MIN_CACHE_SIZE_BYTES`] /
    /// [`FjallConfig::MAX_CACHE_SIZE_BYTES`]. Out-of-range values return
    /// [`JournalError::InvalidConfig`] before any Fjall call.
    pub fn open(path: impl AsRef<Path>, config: Option<FjallConfig>) -> Result<Self, JournalError> {
        let config = config.unwrap_or_default();
        if config.cache_size_bytes < crate::types::FjallConfig::MIN_CACHE_SIZE_BYTES
            || config.cache_size_bytes > crate::types::FjallConfig::MAX_CACHE_SIZE_BYTES
        {
            return Err(JournalError::InvalidConfig {
                field: "cache_size_bytes",
                reason: "cache size must be in [MIN_CACHE_SIZE_BYTES, MAX_CACHE_SIZE_BYTES]",
            });
        }
        let path_ref = path.as_ref();
        std::fs::create_dir_all(path_ref).map_err(|source| JournalError::ProcessLockIo {
            path: path_ref.to_path_buf().into_boxed_path(),
            source,
        })?;
        let _process_lock = ProcessLock::acquire(path_ref)?;
        let database = fjall::Database::builder(path_ref)
            .cache_size(config.cache_size_bytes)
            .open()?;
        let workflow_source = database.keyspace(KEYSPACE_WORKFLOW_SOURCE, || {
            crate::types::keyspace_options_for(KeyspaceProfile::Cold)
        })?;
        let compiled_ir = database.keyspace(KEYSPACE_COMPILED_IR, || {
            crate::types::keyspace_options_for(KeyspaceProfile::Cold)
        })?;
        let run_header = database.keyspace(KEYSPACE_RUN_HEADER, || {
            crate::types::keyspace_options_for(KeyspaceProfile::Hot)
        })?;
        let run_inputs = database.keyspace(KEYSPACE_RUN_INPUTS, || {
            crate::types::keyspace_options_for(KeyspaceProfile::Cold)
        })?;
        let events = database.keyspace(KEYSPACE_RUN_EVENT, || {
            crate::types::keyspace_options_for(KeyspaceProfile::Hot)
        })?;
        let run_snapshot = database.keyspace(KEYSPACE_RUN_SNAPSHOT, || {
            crate::types::keyspace_options_for(KeyspaceProfile::Cold)
        })?;
        let blob = database.keyspace(KEYSPACE_BLOB, || {
            crate::types::keyspace_options_for(KeyspaceProfile::Blob)
        })?;
        let index_status = database.keyspace(KEYSPACE_INDEX_STATUS, || {
            crate::types::keyspace_options_for(KeyspaceProfile::Hot)
        })?;
        let index_workflow = database.keyspace(KEYSPACE_INDEX_WORKFLOW, || {
            crate::types::keyspace_options_for(KeyspaceProfile::Hot)
        })?;
        let index_action = database.keyspace(KEYSPACE_INDEX_ACTION, || {
            crate::types::keyspace_options_for(KeyspaceProfile::Hot)
        })?;
        let emergency_deny = database.keyspace(KEYSPACE_EMERGENCY_DENY, || {
            crate::types::keyspace_options_for(KeyspaceProfile::Hot)
        })?;
        let artifact_acceptance = database.keyspace(KEYSPACE_ARTIFACT_ACCEPTANCE, || {
            crate::types::keyspace_options_for(KeyspaceProfile::Hot)
        })?;
        Ok(Self {
            database,
            workflow_source,
            compiled_ir,
            run_header,
            run_inputs,
            events,
            run_snapshot,
            blob,
            index_status,
            index_workflow,
            index_action,
            emergency_deny,
            artifact_acceptance,
            #[cfg(test)]
            fail_next_persist: AtomicBool::new(false),
            #[cfg(test)]
            fail_next_compiled_ir_readback: AtomicBool::new(false),
            #[cfg(test)]
            fail_next_batch_commit: AtomicBool::new(false),
            write_lock: Mutex::new(()),
            owned_writers: crate::owned_writer::OwnedWriterRegistry::new(),
            _process_lock,
        })
    }

    /// Returns all declared keyspace names after a successful open.
    #[must_use]
    pub const fn declared_keyspaces() -> [&'static str; 12] {
        [
            KEYSPACE_WORKFLOW_SOURCE,
            KEYSPACE_COMPILED_IR,
            KEYSPACE_RUN_HEADER,
            KEYSPACE_RUN_EVENT,
            KEYSPACE_RUN_SNAPSHOT,
            KEYSPACE_BLOB,
            KEYSPACE_INDEX_STATUS,
            KEYSPACE_INDEX_WORKFLOW,
            KEYSPACE_INDEX_ACTION,
            KEYSPACE_RUN_INPUTS,
            KEYSPACE_EMERGENCY_DENY,
            KEYSPACE_ARTIFACT_ACCEPTANCE,
        ]
    }
}
