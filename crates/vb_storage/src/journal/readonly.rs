#![forbid(unsafe_code)]

use crate::error::JournalError;
use crate::events::JournalEvent;
use crate::journal::core::FjallJournal;
use vb_core::RunId;

pub struct ReadOnlyJournal(pub(crate) FjallJournal);

impl core::fmt::Debug for ReadOnlyJournal {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ReadOnlyJournal").finish_non_exhaustive()
    }
}

impl ReadOnlyJournal {
    #[must_use]
    #[expect(dead_code)]
    pub(crate) fn new(inner: FjallJournal) -> Self {
        Self(inner)
    }

    pub fn open_inspect_view(path: impl AsRef<std::path::Path>) -> Result<Self, JournalError> {
        let journal = FjallJournal::open(path, None)?;
        Ok(Self(journal))
    }

    #[must_use]
    pub const fn declared_keyspaces() -> [&'static str; 12] {
        FjallJournal::declared_keyspaces()
    }

    pub fn events_for_run(&self, run: RunId) -> Result<Vec<JournalEvent>, JournalError> {
        self.0.events_for_run(run)
    }

    pub fn run_inputs(&self, run: RunId) -> Result<Option<crate::RunInputsRecord>, JournalError> {
        self.0.run_inputs(run)
    }

    pub fn blob(
        &self,
        digest: [u8; crate::constants::DIGEST_BYTES],
    ) -> Result<Option<crate::records::BlobRecord>, JournalError> {
        self.0.blob(digest)
    }

    pub fn has_action_index_entry(&self, key: impl AsRef<[u8]>) -> Result<bool, JournalError> {
        self.0.has_action_index_entry(key)
    }

    pub fn has_status_index_entry(&self, key: impl AsRef<[u8]>) -> Result<bool, JournalError> {
        self.0.has_status_index_entry(key)
    }

    pub fn has_workflow_index_entry(&self, key: impl AsRef<[u8]>) -> Result<bool, JournalError> {
        self.0.has_workflow_index_entry(key)
    }
}
