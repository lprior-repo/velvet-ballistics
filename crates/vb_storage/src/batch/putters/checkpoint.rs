#![forbid(unsafe_code)]

use crate::error::JournalError;

use super::super::types::JournalWriteBatch;
use vb_core::RunId;

impl<'j> JournalWriteBatch<'j> {
    pub fn delete_checkpoints(&mut self, run: RunId) -> Result<(), JournalError> {
        self.journal
            .delete_checkpoints_in_batch(&mut self.inner, run)
    }
}
