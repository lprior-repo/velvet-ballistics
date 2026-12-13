use crate::{batch::JournalWriteBatch, journal::FjallJournal};

impl FjallJournal {
    pub fn batch(&self) -> JournalWriteBatch<'_> {
        JournalWriteBatch::new(self)
    }
}
