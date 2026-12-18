use crate::RuntimeResult;
use crate::journal::{
    RuntimeJournal, RuntimeJournalEvent, SharedRuntimeJournal, StorageRuntimeJournal,
};
use std::sync::Arc;
use vb_storage::{EventSeq, FjallJournal, JournalEvent};

struct BatchPort<F>(StorageRuntimeJournal, F);

pub(crate) fn intercept<F>(db: &Arc<FjallJournal>, handler: F) -> SharedRuntimeJournal
where
    F: Fn(&StorageRuntimeJournal, &[RuntimeJournalEvent], EventSeq) -> RuntimeResult<()>
        + Send
        + Sync
        + 'static,
{
    Arc::new(BatchPort(
        StorageRuntimeJournal::strict(db.clone()),
        handler,
    ))
}

impl<F> RuntimeJournal for BatchPort<F>
where
    F: Fn(&StorageRuntimeJournal, &[RuntimeJournalEvent], EventSeq) -> RuntimeResult<()>
        + Send
        + Sync,
{
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        self.0.durability_profile()
    }

    fn storage_journal(&self) -> Option<Arc<FjallJournal>> {
        self.0.storage_journal()
    }

    fn append(&self, event: RuntimeJournalEvent) -> RuntimeResult<()> {
        self.0.append(event)
    }

    fn append_admission_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: EventSeq,
        inputs: vb_storage::RunInputsRecord,
    ) -> RuntimeResult<()> {
        self.0.append_admission_batch(events, seq, inputs)
    }

    fn append_sequenced(&self, event: RuntimeJournalEvent, seq: EventSeq) -> RuntimeResult<()> {
        self.append_sequenced_batch(&[event], seq)
    }

    fn convert_to_storage_event(
        &self,
        event: RuntimeJournalEvent,
        seq: EventSeq,
    ) -> RuntimeResult<JournalEvent> {
        self.0.convert_to_storage_event(event, seq)
    }

    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: EventSeq,
    ) -> RuntimeResult<()> {
        (self.1)(&self.0, events, seq)
    }

    fn probe(&self) -> RuntimeResult<()> {
        self.0.probe()
    }
}
