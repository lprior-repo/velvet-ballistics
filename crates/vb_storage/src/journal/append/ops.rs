use crate::{
    error::JournalError, events::JournalEvent, inputs::RunInputsRecord, journal::FjallJournal,
    keys::run_event_key, types::DurabilityProfile,
};

impl FjallJournal {
    pub fn append_journaled(&self, event: &JournalEvent) -> Result<(), JournalError> {
        self.append_unfsynced(event)
    }

    pub fn append_strict(&self, event: &JournalEvent) -> Result<(), JournalError> {
        if !event.is_valid() {
            return Err(JournalError::InvalidEvent);
        }
        let guard = self
            .write_lock
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;
        let key = run_event_key(event.run_id(), event.seq())?;
        if self.events.contains_key(key)? {
            return Err(JournalError::DuplicateEvent {
                run: event.run_id(),
                seq: event.seq(),
            });
        }
        let mut batch = self.batch();
        batch.append_event(event)?;
        batch.strict().commit_locked(&guard)
    }

    pub fn append_strict_batch(&self, events: &[JournalEvent]) -> Result<(), JournalError> {
        if events.is_empty() {
            return Ok(());
        }
        let guard = self
            .write_lock
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;
        let mut batch = self.batch();
        for event in events {
            batch.append_event(event)?;
        }
        batch.strict().commit_locked(&guard)
    }
    pub fn append_runtime_admission_batch(
        &self,
        events: &[JournalEvent],
        inputs: &RunInputsRecord,
        profile: DurabilityProfile,
    ) -> Result<(), JournalError> {
        if events.is_empty() {
            return Err(JournalError::InvalidEvent);
        }
        crate::inputs::validate_admission_inputs(events, inputs)?;
        let guard = self
            .write_lock
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;
        if let Some(existing) = self.run_inputs(inputs.run())?
            && existing != *inputs
        {
            return Err(JournalError::PayloadDigestMismatch);
        }
        let mut batch = self.batch();
        for event in events {
            batch.append_event(event)?;
        }
        batch.put_run_inputs(inputs)?;
        if profile == DurabilityProfile::Strict {
            batch.strict().commit_locked(&guard)
        } else {
            batch.commit_locked(&guard)
        }
    }
}
