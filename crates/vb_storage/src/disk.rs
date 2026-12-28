#![forbid(unsafe_code)]
//! The one place where this crate asks fjall to sync a journal file. A promise that has
//! to outlive a power loss is given behind one of these calls, and tests ask the disk how
//! much of the file such a call has covered.

use fjall::{Database, OwnedWriteBatch, PersistMode};
use std::path::Path;

#[cfg(any(test, feature = "test-util"))]
mod synced_end;
#[cfg(any(test, feature = "test-util"))]
pub use synced_end::lose_power;

pub(crate) struct Disk {
    #[cfg(any(test, feature = "test-util"))]
    synced: synced_end::SyncedEnd,
}

impl Disk {
    pub(crate) fn new(_directory: &Path) -> Self {
        Self {
            #[cfg(any(test, feature = "test-util"))]
            synced: synced_end::SyncedEnd::new(_directory),
        }
    }

    /// Writes the batch. A synced one covers everything written before it too.
    pub(crate) fn commit(&self, batch: OwnedWriteBatch, synced: bool) -> fjall::Result<()> {
        let mode = synced.then_some(PersistMode::SyncAll);
        batch.durability(mode).commit()?;
        #[cfg(any(test, feature = "test-util"))]
        if mode.is_some() {
            self.synced.cover();
        }
        Ok(())
    }

    pub(crate) fn sync(&self, database: &Database) -> fjall::Result<()> {
        database.persist(PersistMode::SyncAll)?;
        #[cfg(any(test, feature = "test-util"))]
        self.synced.cover();
        Ok(())
    }
}
