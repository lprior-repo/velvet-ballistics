use super::table::FixedTable;
use super::types::{Capacity, Generations, Key};
use super::{OwnedWriterError as Error, OwnedWriterQuarantine as Reason};
use std::sync::{Mutex, MutexGuard, OnceLock, TryLockError};

#[derive(Default)]
pub(crate) struct OwnedWriterRegistry {
    gate: Mutex<Generations>,
    table: OnceLock<FixedTable>,
}

impl OwnedWriterRegistry {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> Result<MutexGuard<'_, Generations>, Error> {
        classify_lock(self.gate.try_lock())
    }

    pub(super) fn acquire(&self, run: vb_core::RunId, capacity: Capacity) -> Result<Key, Error> {
        let mut generations = self.lock()?;
        generations.ensure_available()?;
        if self.table.get().is_none() {
            let table = FixedTable::new(capacity)?;
            self.table
                .set(table)
                .map_err(|_| Error::RegistryInvariant)?;
        }
        let table = self.table.get().ok_or(Error::RegistryInvariant)?;
        table.matching_capacity(capacity)?;
        let index = table.vacant(run)?;
        let key = Key {
            run,
            index,
            generation: generations.issue()?,
        };
        table.claim(key)?;
        Ok(key)
    }

    fn entry(&self, key: Key) -> Result<&super::entry::Entry, Error> {
        self.table
            .get()
            .ok_or(Error::StaleOwnership { run: key.run })?
            .entry(key)
    }

    pub(super) fn validate(&self, key: Key) -> Result<(), Error> {
        let generations = self.lock()?;
        generations.ensure_available()?;
        if let Some(reason) = self.entry(key)?.reason()? {
            return Err(Error::Quarantined {
                run: key.run,
                reason,
            });
        }
        Ok(())
    }

    pub(super) fn quarantine(&self, key: Key, reason: Reason) -> Result<Reason, Error> {
        self.entry(key)?.quarantine(key, reason)
    }

    pub(super) fn release(&self, key: Key) -> Result<(), Error> {
        let _guard = self.lock()?;
        self.entry(key)?.release(key)
    }

    pub(super) fn release_on_drop(&self, key: Key) {
        match self.release(key) {
            Ok(()) => {}
            Err(Error::Contended | Error::Poisoned | Error::Quarantined { .. }) => {}
            Err(Error::StaleOwnership { .. } | Error::WrongStore) => {}
            Err(
                Error::InvalidCapacity { .. }
                | Error::CapacityMismatch { .. }
                | Error::AllocationRefused
                | Error::Full { .. }
                | Error::Busy { .. }
                | Error::GenerationExhausted
                | Error::RegistryInvariant,
            ) => {}
        }
    }
}

#[cfg(test)]
#[path = "registry/tests.rs"]
mod tests;

fn classify_lock(
    result: std::sync::TryLockResult<MutexGuard<'_, Generations>>,
) -> Result<MutexGuard<'_, Generations>, Error> {
    match result {
        Ok(guard) => Ok(guard),
        Err(TryLockError::WouldBlock) => Err(Error::Contended),
        Err(TryLockError::Poisoned(_)) => Err(Error::Poisoned),
    }
}
