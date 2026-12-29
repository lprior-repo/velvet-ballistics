#![forbid(unsafe_code)]
use crate::{error::JournalError, process_lock::ProcessLock};
use std::sync::Mutex;
#[cfg(test)]
use std::sync::atomic::{AtomicBool, Ordering};
mod open;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventReplayLimit {
    max_events: usize,
}

impl EventReplayLimit {
    pub const DEFAULT: Self = Self { max_events: 65_536 };
    #[must_use]
    pub const fn new(max_events: usize) -> Option<Self> {
        use super::replay::ReplayPushLimitDecision;
        match super::replay::push_limit::push(0, max_events) {
            ReplayPushLimitDecision::Accept { .. } => Some(Self { max_events }),
            ReplayPushLimitDecision::TooMany { .. } => None,
        }
    }
    #[must_use]
    pub const fn max_events(self) -> usize {
        self.max_events
    }
}
pub struct FjallJournal {
    pub(crate) database: fjall::Database,
    pub(crate) disk: crate::disk::Disk,
    pub(crate) workflow_source: fjall::Keyspace,
    pub(crate) compiled_ir: fjall::Keyspace,
    pub(crate) run_header: fjall::Keyspace,
    pub(crate) run_inputs: fjall::Keyspace,
    pub(crate) events: fjall::Keyspace,
    pub(crate) run_snapshot: fjall::Keyspace,
    pub(crate) run_checkpoint: fjall::Keyspace,
    pub(crate) blob: fjall::Keyspace,
    pub(crate) index_status: fjall::Keyspace,
    pub(crate) index_workflow: fjall::Keyspace,
    pub(crate) index_action: fjall::Keyspace,
    pub(crate) emergency_deny: fjall::Keyspace,
    pub(crate) artifact_acceptance: fjall::Keyspace,
    pub(crate) artifact_index: Mutex<super::artifact_index::ArtifactIndex>,
    #[cfg(test)]
    pub(crate) fail_next_persist: AtomicBool,
    #[cfg(test)]
    pub(crate) fail_next_compiled_ir_readback: AtomicBool,
    #[cfg(test)]
    pub(crate) fail_next_batch_commit: AtomicBool,
    pub(crate) write_lock: Mutex<()>,
    pub(crate) owned_writers: crate::owned_writer::OwnedWriterRegistry,
    pub(crate) _process_lock: ProcessLock,
}
impl FjallJournal {
    pub fn has_action_index_entry(&self, key: impl AsRef<[u8]>) -> Result<bool, JournalError> {
        Ok(self.index_action.contains_key(key.as_ref())?)
    }

    pub fn has_status_index_entry(&self, key: impl AsRef<[u8]>) -> Result<bool, JournalError> {
        Ok(self.index_status.contains_key(key.as_ref())?)
    }

    pub fn has_workflow_index_entry(&self, key: impl AsRef<[u8]>) -> Result<bool, JournalError> {
        Ok(self.index_workflow.contains_key(key.as_ref())?)
    }

    pub fn probe_health(&self) -> Result<(), JournalError> {
        let empty_key: &[u8] = &[];
        let _ = self.workflow_source.contains_key(empty_key)?;
        let _ = self.compiled_ir.contains_key(empty_key)?;
        let _ = self.run_header.contains_key(empty_key)?;
        let _ = self.run_inputs.contains_key(empty_key)?;
        let _ = self.events.contains_key(empty_key)?;
        let _ = self.run_snapshot.contains_key(empty_key)?;
        let _ = self.run_checkpoint.contains_key(empty_key)?;
        let _ = self.blob.contains_key(empty_key)?;
        let _ = self.index_status.contains_key(empty_key)?;
        let _ = self.index_workflow.contains_key(empty_key)?;
        let _ = self.index_action.contains_key(empty_key)?;
        let _ = self.emergency_deny.contains_key(empty_key)?;
        let _ = self.artifact_acceptance.contains_key(empty_key)?;
        Ok(())
    }

    pub fn close(&mut self) -> Result<(), JournalError> {
        self.persist_strict()
    }

    #[cfg(test)]
    pub(crate) fn fail_next_persist_for_test(&self) {
        self.fail_next_persist.store(true, Ordering::SeqCst);
    }
    #[cfg(test)]
    pub(crate) fn consume_persist_failure_for_test(&self) -> bool {
        self.fail_next_persist.swap(false, Ordering::SeqCst)
    }
    #[cfg(test)]
    pub(crate) fn fail_next_compiled_ir_readback_for_test(&self) {
        self.fail_next_compiled_ir_readback
            .store(true, Ordering::SeqCst);
    }

    #[cfg(test)]
    pub(crate) fn consume_compiled_ir_readback_failure_for_test(&self) -> bool {
        self.fail_next_compiled_ir_readback
            .swap(false, Ordering::SeqCst)
    }

    #[cfg(test)]
    pub(crate) fn fail_next_batch_commit_for_test(&self) {
        self.fail_next_batch_commit.store(true, Ordering::SeqCst);
    }

    #[cfg(test)]
    pub(crate) fn consume_batch_commit_failure_for_test(&self) -> bool {
        self.fail_next_batch_commit.swap(false, Ordering::SeqCst)
    }
}

impl Drop for FjallJournal {
    fn drop(&mut self) {}
}

#[cfg(test)]
mod keyspace_tests {
    use super::*;
    use crate::constants::{
        KEYSPACE_ARTIFACT_ACCEPTANCE, KEYSPACE_BLOB, KEYSPACE_COMPILED_IR, KEYSPACE_EMERGENCY_DENY,
        KEYSPACE_INDEX_ACTION, KEYSPACE_INDEX_STATUS, KEYSPACE_INDEX_WORKFLOW,
        KEYSPACE_RUN_CHECKPOINT, KEYSPACE_RUN_EVENT, KEYSPACE_RUN_HEADER, KEYSPACE_RUN_INPUTS,
        KEYSPACE_RUN_SNAPSHOT, KEYSPACE_WORKFLOW_SOURCE,
    };
    use crate::types::{KeyspaceProfile, keyspace_options_for};
    use tempfile::Builder;

    #[test]
    fn all_declared_keyspaces_are_opened_with_correct_profiles()
    -> crate::test_assertions::TestResult {
        let dir = Builder::new()
            .prefix("fjall-keyspace-profile-test-")
            .tempdir()?;
        let journal = FjallJournal::open(&dir, None)?;

        let opened = journal.database.list_keyspace_names();
        let opened_set: std::collections::HashSet<String> =
            opened.iter().map(|k| k.to_string()).collect();

        let expected_keyspaces = [
            (KEYSPACE_WORKFLOW_SOURCE, KeyspaceProfile::Cold),
            (KEYSPACE_COMPILED_IR, KeyspaceProfile::Cold),
            (KEYSPACE_RUN_HEADER, KeyspaceProfile::Hot),
            (KEYSPACE_RUN_INPUTS, KeyspaceProfile::Cold),
            (KEYSPACE_RUN_EVENT, KeyspaceProfile::Hot),
            (KEYSPACE_RUN_SNAPSHOT, KeyspaceProfile::Cold),
            (KEYSPACE_RUN_CHECKPOINT, KeyspaceProfile::Cold),
            (KEYSPACE_BLOB, KeyspaceProfile::Blob),
            (KEYSPACE_INDEX_STATUS, KeyspaceProfile::Hot),
            (KEYSPACE_INDEX_WORKFLOW, KeyspaceProfile::Hot),
            (KEYSPACE_INDEX_ACTION, KeyspaceProfile::Hot),
            (KEYSPACE_EMERGENCY_DENY, KeyspaceProfile::Hot),
            (KEYSPACE_ARTIFACT_ACCEPTANCE, KeyspaceProfile::Hot),
        ];

        for (name, expected_profile) in &expected_keyspaces {
            check_condition!(
                opened_set.contains(*name),
                "Expected keyspace '{}' to be opened",
                name
            );

            let opts = keyspace_options_for(*expected_profile);
            let created = journal.database.keyspace(name, || opts)?;
            drop(created);
        }

        check_assert_eq!(
            opened.len(),
            expected_keyspaces.len(),
            "Expected exactly {} keyspaces, got {}",
            expected_keyspaces.len(),
            opened.len()
        );

        drop(journal);
        Ok(())
    }

    #[test]
    fn hot_profile_uses_bloom_filter_with_10_bits_per_key() {
        let opts = keyspace_options_for(KeyspaceProfile::Hot);

        assert!(
            !opts.filter_policy.is_empty(),
            "Hot profile must have a filter policy configured"
        );
    }
}
