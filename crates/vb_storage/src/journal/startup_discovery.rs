use crate::{
    JournalError,
    codec::{decode_journal_event, validate_replayed_event},
    constants::{
        JOURNAL_KEY_BYTES, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES, PREFIX_RUN_EVENT,
    },
    headers::decode_scanned_header,
    journal::FjallJournal,
    keys::decode_storage_key,
    types::StorageKey,
};
use fjall::Readable;
use std::num::NonZeroUsize;
use vb_core::RunId;

#[derive(Debug, thiserror::Error)]
pub enum StartupDiscoveryError<E: std::error::Error + 'static> {
    #[error("invalid startup discovery limit")]
    InvalidLimit,
    #[error("startup discovery exceeds {limit} rows")]
    RowLimitExceeded { limit: usize },
    #[error("startup discovery exceeds {limit} encoded bytes")]
    ByteLimitExceeded { limit: usize },
    #[error("startup discovery allocation failed")]
    AllocationFailed,
    #[error("startup discovery storage failure: {0}")]
    Storage(#[source] JournalError),
    #[error("startup discovery visitor failure: {0}")]
    Visitor(#[source] E),
}

impl FjallJournal {
    pub fn try_for_each_startup_run_bounded<E, F>(
        &self,
        max_rows: NonZeroUsize,
        max_encoded_bytes: NonZeroUsize,
        visit: F,
    ) -> Result<(), StartupDiscoveryError<E>>
    where
        E: std::error::Error + 'static,
        F: FnMut(RunId) -> Result<(), E>,
    {
        self.try_for_each_startup_run_with_snapshot(
            max_rows,
            max_encoded_bytes,
            visit,
            || self.database.snapshot(),
            || Ok(()),
        )
    }

    fn try_for_each_startup_run_with_snapshot<E, F, S, H>(
        &self,
        max_rows: NonZeroUsize,
        max_encoded_bytes: NonZeroUsize,
        mut visit: F,
        mut make_snapshot: S,
        mut after_headers: H,
    ) -> Result<(), StartupDiscoveryError<E>>
    where
        E: std::error::Error + 'static,
        F: FnMut(RunId) -> Result<(), E>,
        S: FnMut() -> fjall::Snapshot,
        H: FnMut() -> Result<(), JournalError>,
    {
        let probe = max_rows
            .get()
            .checked_add(1)
            .ok_or(StartupDiscoveryError::InvalidLimit)?;
        let mut runs = Vec::new();
        runs.try_reserve_exact(max_rows.get())
            .map_err(|_| StartupDiscoveryError::AllocationFailed)?;
        let snapshot = make_snapshot();
        let mut rows = 0usize;
        let mut bytes = 0usize;
        for (keyspace, is_header) in [(&self.run_header, true), (&self.events, false)] {
            for item in snapshot.iter(keyspace).take(probe) {
                rows = rows
                    .checked_add(1)
                    .ok_or(StartupDiscoveryError::InvalidLimit)?;
                if rows > max_rows.get() {
                    return Err(StartupDiscoveryError::RowLimitExceeded {
                        limit: max_rows.get(),
                    });
                }
                let (key, value) = item
                    .into_inner()
                    .map_err(JournalError::from)
                    .map_err(StartupDiscoveryError::Storage)?;
                bytes = bytes
                    .checked_add(value.len())
                    .filter(|total| *total <= max_encoded_bytes.get())
                    .ok_or(StartupDiscoveryError::ByteLimitExceeded {
                        limit: max_encoded_bytes.get(),
                    })?;
                let run = if is_header {
                    decode_scanned_header(key.as_ref(), value.as_ref()).map(|header| header.run)
                } else {
                    decode_discovery_event(key.as_ref(), value.as_ref())
                }
                .map_err(StartupDiscoveryError::Storage)?;
                runs.push(run);
            }
            if is_header {
                after_headers().map_err(StartupDiscoveryError::Storage)?;
            }
        }
        runs.sort_unstable();
        runs.dedup();
        for run in runs {
            visit(run).map_err(StartupDiscoveryError::Visitor)?;
        }
        Ok(())
    }
}

fn decode_discovery_event(key: &[u8], value: &[u8]) -> Result<RunId, JournalError> {
    let (run, seq) = match decode_storage_key(key) {
        Ok(StorageKey::RunEvent { run, seq }) => (run, seq),
        Ok(_) | Err(_) => {
            return Err(JournalError::MalformedKeyspaceRow {
                prefix: PREFIX_RUN_EVENT,
                expected_len: JOURNAL_KEY_BYTES,
                actual_len: key.len(),
            });
        }
    };
    let (envelope, event) =
        decode_journal_event(value, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES)?;
    if envelope.sequence != seq.get() || event.seq() != seq {
        return Err(JournalError::ReplayKeyMismatch {
            run,
            key_seq: seq.get(),
            payload_seq: event.seq().get(),
        });
    }
    validate_replayed_event(run, seq, &event)?;
    Ok(run)
}

#[cfg(test)]
#[path = "startup_discovery_tests.rs"]
mod tests;
