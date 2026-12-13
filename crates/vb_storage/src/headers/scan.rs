#![forbid(unsafe_code)]
use super::decode_scanned_header;
use crate::records::RunHeaderRecord;
use crate::{error::JournalError, journal::FjallJournal};

#[derive(Debug, thiserror::Error)]
pub enum RunHeaderScanError<E: std::error::Error + 'static> {
    #[error("invalid bounded run-header scan limit")]
    InvalidLimit,
    #[error("run-header scan exceeds limit {limit}")]
    LimitExceeded { limit: usize },
    #[error("run-header scan failed: {0}")]
    Storage(#[source] JournalError),
    #[error("run-header visitor failed: {0}")]
    Visitor(#[source] E),
}

impl FjallJournal {
    #[doc = r###"```
fn scan(journal: &vb_storage::FjallJournal) -> Result<(), vb_storage::headers::RunHeaderScanError<vb_storage::JournalError>> {
    journal.try_for_each_run_header_bounded(std::num::NonZeroUsize::MIN, |_header| Ok(()))
}
```"###]
    pub fn try_for_each_run_header_bounded<E, F>(
        &self,
        limit: std::num::NonZeroUsize,
        mut visit: F,
    ) -> Result<(), RunHeaderScanError<E>>
    where
        E: std::error::Error + 'static,
        F: FnMut(RunHeaderRecord) -> Result<(), E>,
    {
        use fjall::Readable;
        let probe = limit
            .get()
            .checked_add(1)
            .ok_or(RunHeaderScanError::InvalidLimit)?;
        let snapshot = self.database.snapshot();
        let mut count = 0usize;
        for item in snapshot.iter(&self.run_header).take(probe) {
            count = count
                .checked_add(1)
                .ok_or(RunHeaderScanError::InvalidLimit)?;
            if count > limit.get() {
                return Err(RunHeaderScanError::LimitExceeded { limit: limit.get() });
            }
            let (key, value) = item
                .into_inner()
                .map_err(JournalError::from)
                .map_err(RunHeaderScanError::Storage)?;
            decode_scanned_header(key.as_ref(), value.as_ref())
                .map_err(RunHeaderScanError::Storage)?;
        }
        for item in snapshot.iter(&self.run_header).take(limit.get()) {
            let (key, value) = item
                .into_inner()
                .map_err(JournalError::from)
                .map_err(RunHeaderScanError::Storage)?;
            let header = decode_scanned_header(key.as_ref(), value.as_ref())
                .map_err(RunHeaderScanError::Storage)?;
            visit(header).map_err(RunHeaderScanError::Visitor)?;
        }
        Ok(())
    }
}
