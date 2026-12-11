#![forbid(unsafe_code)]
//! Run header storage operations.
//!
//! Provides storage and retrieval of run metadata records.

use crate::{
    codec::decode_record,
    constants::{MAGIC_INDEX_RECORD, PREFIX_RUN_HEADER, RUN_ONLY_KEY_BYTES},
    error::JournalError,
    keys::{decode_storage_key, run_header_key},
    records::RunHeaderRecord,
    types::{RecordEnvelope, StorageKey},
};

use crate::journal::FjallJournal;
mod scan;
pub use scan::RunHeaderScanError;

impl FjallJournal {
    /// Stores run metadata by run id with a strict durability barrier.
    ///
    /// Stages the run header into a single atomic `JournalWriteBatch` and
    /// commits it with `PersistMode::SyncAll` under `write_lock`, so the
    /// header is never visible to readers without being durable on disk.
    pub fn put_run_header(&self, record: &RunHeaderRecord) -> Result<(), JournalError> {
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;
        let mut batch = self.batch();
        batch.put_run_header(record)?;
        batch.strict().commit()
    }

    /// Loads run metadata by run id.
    ///
    /// Returns `Err(InvalidRunId)` if `run` is zero, as zero is not a valid run identifier
    /// per the storage contract.
    pub fn run_header(&self, run: vb_core::RunId) -> Result<Option<RunHeaderRecord>, JournalError> {
        if run.get() == 0 {
            return Err(JournalError::InvalidRunId { run });
        }
        let key = run_header_key(run)?;
        self.decode_optional_with(
            &self.run_header,
            key.as_slice(),
            MAGIC_INDEX_RECORD,
            crate::constants::MAX_RUN_HEADER_BYTES,
            |envelope, record| validate_run_header_read(envelope, run, record),
        )
    }

    /// Loads all run metadata records in key order.
    ///
    /// Scans the run-header keyspace with
    /// [`KeyspaceScanPolicy::FailClosed`](crate::keys::KeyspaceScanPolicy::FailClosed)
    /// (the production default): if a row's key is not exactly
    /// `RUN_ONLY_KEY_BYTES` long, the scan aborts and surfaces
    /// [`JournalError::MalformedKeyspaceRow`] instead of silently
    /// dropping the row or producing an inconsistent `headers` vector.
    pub fn run_headers(&self) -> Result<Vec<RunHeaderRecord>, JournalError> {
        // CC-003 capacity hint: 16 is a Holzmann-Rust bounded knowledge
        // estimate for the typical case (per-workflow running set of
        // active runs). The Vec grows via standard doubling if more
        // headers exist, but this avoids the initial 0->4 doubling.
        let mut headers = Vec::with_capacity(16);
        let prefix = [PREFIX_RUN_HEADER];
        for item in self.run_header.prefix(prefix) {
            let (raw_key, value) = item.into_inner()?;
            let run = run_from_header_key(raw_key.as_ref())?;
            let (envelope, header) = decode_record(
                value.as_ref(),
                MAGIC_INDEX_RECORD,
                crate::constants::MAX_RUN_HEADER_BYTES,
            )?;
            validate_run_header_read(&envelope, run, &header)?;
            headers.push(header);
        }
        Ok(headers)
    }
}

fn validate_run_header_read(
    envelope: &RecordEnvelope,
    run: vb_core::RunId,
    record: &RunHeaderRecord,
) -> Result<(), JournalError> {
    if record.run != run {
        return Err(JournalError::WrongRun {
            expected: run,
            actual: record.run,
        });
    }
    if envelope.sequence != run.get() {
        return Err(JournalError::ReplayEnvelopeSequenceMismatch {
            run,
            envelope_seq: envelope.sequence,
            payload_seq: run.get(),
        });
    }
    Ok(())
}

fn run_from_header_key(key: &[u8]) -> Result<vb_core::RunId, JournalError> {
    match decode_storage_key(key) {
        Ok(StorageKey::RunHeader { run }) => Ok(run),
        Ok(_) | Err(_) => Err(JournalError::MalformedKeyspaceRow {
            prefix: PREFIX_RUN_HEADER,
            expected_len: RUN_ONLY_KEY_BYTES,
            actual_len: key.len(),
        }),
    }
}

pub(crate) fn decode_scanned_header(
    key: &[u8],
    value: &[u8],
) -> Result<RunHeaderRecord, JournalError> {
    let run = run_from_header_key(key)?;
    let (envelope, header) = decode_record(
        value,
        MAGIC_INDEX_RECORD,
        crate::constants::MAX_RUN_HEADER_BYTES,
    )?;
    if envelope.record_kind != crate::records::RecordKind::RunHeader.id() {
        return Err(JournalError::RecordKindPayloadMismatch {
            envelope_kind: envelope.record_kind,
            payload_kind: crate::records::RecordKind::RunHeader.id(),
        });
    }
    validate_run_header_read(&envelope, run, &header)?;
    Ok(header)
}

#[cfg(test)]
#[path = "startup_header_scan_tests.rs"]
mod startup_header_scan_tests;

#[cfg(test)]
mod put_run_header_atomicity_tests {
    use std::sync::{Arc, Barrier};
    use std::thread;

    use crate::{
        constants::DIGEST_BYTES, error::JournalError, journal::FjallJournal,
        records::RunHeaderRecord,
    };
    use vb_core::{RunId, WorkflowDigest, WorkflowId};

    fn make_header(run: RunId) -> RunHeaderRecord {
        RunHeaderRecord {
            run,
            workflow_id: WorkflowId::new(1),
            compiled_digest: WorkflowDigest::from_bytes([0xAB; DIGEST_BYTES]),
            status: 1,
            accepted_at_ms: 1_000,
        }
    }

    fn open_temp_journal() -> Result<(tempfile::TempDir, Arc<FjallJournal>), String> {
        let dir = tempfile::tempdir().map_err(|e| format!("tempdir failed: {e}"))?;
        let journal =
            FjallJournal::open(dir.path(), None).map_err(|e| format!("open failed: {e}"))?;
        Ok((dir, Arc::new(journal)))
    }

    #[test]
    fn put_run_header_commit_failure_leaves_header_invisible_and_retry_succeeds()
    -> Result<(), String> {
        let (_dir, journal) = open_temp_journal()?;
        let run = RunId::new(501);
        let header = make_header(run);

        journal.fail_next_batch_commit_for_test();
        let failed = journal.put_run_header(&header);
        if !matches!(failed, Err(JournalError::Fjall(_))) {
            return Err(format!(
                "expected injected Fjall commit error, got {failed:?}"
            ));
        }

        let visible_after_failure = journal
            .run_header(run)
            .map_err(|e| format!("run_header read failed: {e}"))?;
        if visible_after_failure.is_some() {
            return Err(String::from(
                "run header must not be visible after failed atomic batch commit",
            ));
        }

        journal
            .put_run_header(&header)
            .map_err(|e| format!("retry put_run_header failed: {e}"))?;
        let loaded = journal
            .run_header(run)
            .map_err(|e| format!("run_header read after retry failed: {e}"))?;
        if loaded.as_ref() != Some(&header) {
            return Err(format!("expected {header:?}, got {loaded:?}"));
        }
        Ok(())
    }

    #[test]
    fn put_run_header_rejects_zero_run_id_without_storing() -> Result<(), String> {
        let (_dir, journal) = open_temp_journal()?;
        let invalid = make_header(RunId::new(0));
        let outcome = journal.put_run_header(&invalid);
        if !matches!(
            outcome,
            Err(JournalError::InvalidRunId { run }) if run == RunId::new(0)
        ) {
            return Err(format!("expected InvalidRunId(0), got {outcome:?}"));
        }
        let all = journal
            .run_headers()
            .map_err(|e| format!("run_headers failed: {e}"))?;
        if !all.is_empty() {
            return Err(format!("expected 0 stored headers, got {}", all.len()));
        }
        Ok(())
    }

    #[test]
    fn put_run_header_concurrent_writes_serialize_cleanly() -> Result<(), String> {
        let (_dir, journal) = open_temp_journal()?;
        let barrier = Arc::new(Barrier::new(4));
        let mut handles = Vec::with_capacity(4);

        for run_num in 1u64..=4u64 {
            let journal_ref = Arc::clone(&journal);
            let barrier_ref = Arc::clone(&barrier);
            handles.push(thread::spawn(move || {
                let _wait = barrier_ref.wait();
                journal_ref.put_run_header(&make_header(RunId::new(run_num)))
            }));
        }

        for handle in handles {
            let outcome = handle
                .join()
                .map_err(|_| String::from("worker thread panicked"))?;
            outcome.map_err(|e| format!("concurrent put_run_header failed: {e}"))?;
        }

        let all = journal
            .run_headers()
            .map_err(|e| format!("run_headers failed: {e}"))?;
        if all.len() != 4 {
            return Err(format!("expected 4 stored headers, got {}", all.len()));
        }
        Ok(())
    }
}
