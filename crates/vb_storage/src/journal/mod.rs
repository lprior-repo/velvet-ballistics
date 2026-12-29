#![forbid(unsafe_code)]

pub(crate) mod admission;
pub mod core;
pub(crate) use self::admission::{verify_compiled_ir_record_digest, verify_content_digest};
pub(crate) mod append;
mod append_baseline;
mod append_place;
pub(crate) mod artifact_acceptance;
pub(crate) mod artifact_index;
pub(crate) mod batch;
mod emergency_deny;
pub use self::emergency_deny::EmergencyDenyState;
pub(crate) use self::emergency_deny::{EMERGENCY_DENY_ACTIVE_MARKER, EMERGENCY_DENY_KEY};
pub mod checkpoints;
pub mod incident;
#[cfg(any(test, feature = "test-util"))]
pub(crate) mod injection;
pub(crate) mod internal;
pub mod parse;
pub mod readonly;
pub(crate) mod replay;
pub(crate) mod source;
pub mod startup_discovery;

#[cfg(test)]
mod append_place_tests;
#[cfg(test)]
mod checkpoints_tests;
#[cfg(test)]
mod emergency_deny_tests;
#[cfg(test)]
mod journal_event_tests;
#[cfg(test)]
mod regression_tests_vb_1rqz7;
#[cfg(test)]
mod regression_tests_vb_xsu4g;
#[cfg(test)]
mod tests;

pub use self::core::{EventReplayLimit, FjallJournal};
pub use self::parse::parse_event;
pub use self::readonly::ReadOnlyJournal;

#[cfg(test)]
pub(crate) mod write_fence;

#[cfg(feature = "test-util")]
#[derive(Debug, thiserror::Error)]
pub enum TemporaryJournalError {
    #[error("failed to create temp dir: {0}")]
    Directory(#[from] std::io::Error),
    #[error("failed to open database: {0}")]
    Open(#[from] crate::error::JournalError),
}

/// Raw fixtures are restricted to a fresh temporary journal, never a caller's store.
#[cfg(feature = "test-util")]
pub struct TemporaryJournal {
    journal: FjallJournal,
    directory: tempfile::TempDir,
}

#[cfg(feature = "test-util")]
impl TemporaryJournal {
    pub fn open() -> Result<Self, TemporaryJournalError> {
        let directory = tempfile::tempdir()?;
        let journal = FjallJournal::open(directory.path(), None)?;
        Ok(Self { journal, directory })
    }

    pub fn path(&self) -> &std::path::Path {
        self.directory.path()
    }

    pub fn database(&self) -> &fjall::Database {
        &self.journal.database
    }
}
