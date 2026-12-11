#![forbid(unsafe_code)]
use super::decode_scanned_header;
use crate::records::RunHeaderRecord;
use crate::{error::JournalError, journal::FjallJournal};

/// Failure of a complete bounded run-header scan or its visitor.
#[derive(Debug, thiserror::Error)]
pub enum RunHeaderScanError<E: std::error::Error + 'static> {
    /// The limit cannot admit a bounded overflow probe.
    #[error("invalid bounded run-header scan limit")]
    InvalidLimit,
    /// More headers exist than the scan permits.
    #[error("run-header scan exceeds limit {limit}")]
    LimitExceeded {
        /// Configured maximum number of headers.
        limit: usize,
    },
    /// A key, envelope or storage operation failed.
    #[error("run-header scan failed: {0}")]
    Storage(#[source] JournalError),
    /// The visitor refused a validated header.
    #[error("run-header visitor failed: {0}")]
    Visitor(#[source] E),
}

impl FjallJournal {
    /// Visits a complete bounded snapshot in key order after validating every row.
    ///
    /// Overflow or malformed rows fail before any visitor runs. Each pass decodes
    /// one record at a time from the same pinned snapshot.
    ///
    /// # Examples
    /// ```
    /// fn scan(journal: &vb_storage::FjallJournal) -> Result<(), vb_storage::headers::RunHeaderScanError<vb_storage::JournalError>> {
    ///     journal.try_for_each_run_header_bounded(std::num::NonZeroUsize::MIN, |_header| Ok(()))
    /// }
    /// ```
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
