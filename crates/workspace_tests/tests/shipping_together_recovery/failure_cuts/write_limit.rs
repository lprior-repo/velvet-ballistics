#![forbid(unsafe_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use vb_runtime::journal::{RuntimeJournal, RuntimeJournalEvent, StorageRuntimeJournal};
use vb_storage::{EventSeq, FjallJournal, JournalEvent};

/// A journal that accepts a number of writes and refuses every later one, so
/// the disk holds exactly what a process that died there had committed.
pub(super) struct WriteLimit {
    inner: StorageRuntimeJournal,
    left: AtomicUsize,
}

impl WriteLimit {
    pub(super) fn new(journal: Arc<FjallJournal>, writes: usize) -> Self {
        Self {
            inner: StorageRuntimeJournal::strict(journal),
            left: AtomicUsize::new(writes),
        }
    }

    fn take(&self) -> vb_runtime::RuntimeResult<()> {
        self.left
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                left.checked_sub(1)
            })
            .map(|_| ())
            .map_err(|_| vb_runtime::RuntimeError::JournalPoisoned)
    }
}

impl RuntimeJournal for WriteLimit {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        Some(vb_storage::DurabilityProfile::Strict)
    }

    fn append(&self, event: RuntimeJournalEvent) -> vb_runtime::RuntimeResult<()> {
        self.take()?;
        self.inner.append(event)
    }

    fn storage_journal(&self) -> Option<Arc<FjallJournal>> {
        self.inner.storage_journal()
    }

    fn append_sequenced(
        &self,
        event: RuntimeJournalEvent,
        seq: EventSeq,
    ) -> vb_runtime::RuntimeResult<()> {
        self.append_sequenced_batch(&[event], seq)
    }

    fn convert_to_storage_event(
        &self,
        event: RuntimeJournalEvent,
        seq: EventSeq,
    ) -> vb_runtime::RuntimeResult<JournalEvent> {
        self.inner.convert_to_storage_event(event, seq)
    }

    fn append_attempt_batch(
        &self,
        events: &[RuntimeJournalEvent],
        start_seq: EventSeq,
        attempt: std::num::NonZeroU16,
    ) -> vb_runtime::RuntimeResult<()> {
        self.take()?;
        self.inner.append_attempt_batch(events, start_seq, attempt)
    }

    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        start_seq: EventSeq,
    ) -> vb_runtime::RuntimeResult<()> {
        self.take()?;
        self.inner.append_sequenced_batch(events, start_seq)
    }

    fn probe(&self) -> vb_runtime::RuntimeResult<()> {
        self.inner.probe()
    }
}
