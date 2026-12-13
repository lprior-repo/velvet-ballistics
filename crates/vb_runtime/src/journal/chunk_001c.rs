#[derive(Debug)]
pub struct VolatileRuntimeJournal {
    events: Mutex<Vec<RuntimeJournalEvent>>,
    capacity: usize,
}

impl VolatileRuntimeJournal {
    pub const DEFAULT_CAPACITY: usize = 65_536;

    #[must_use]
    pub const fn new() -> Self {
        Self {
            events: Mutex::new(Vec::new()),
            capacity: Self::DEFAULT_CAPACITY,
        }
    }

    #[must_use]
    pub const fn with_capacity(capacity: NonZeroUsize) -> Self {
        Self {
            events: Mutex::new(Vec::new()),
            capacity: capacity.get(),
        }
    }

    #[must_use]
    pub fn shared() -> SharedRuntimeJournal {
        Arc::new(Self::new())
    }

    pub fn snapshot(&self) -> RuntimeResult<Vec<RuntimeJournalEvent>> {
        let events = self
            .events
            .lock()
            .map_err(|_| crate::RuntimeError::JournalPoisoned)?;
        Ok(events.clone())
    }

    fn reserve_one_event(
        events: &mut Vec<RuntimeJournalEvent>,
        capacity: usize,
    ) -> RuntimeResult<()> {
        events
            .try_reserve(1)
            .map_err(|_| crate::RuntimeError::JournalFull { capacity })
    }
}

fn reserve_batch(
    stored: &mut Vec<RuntimeJournalEvent>,
    events: &[RuntimeJournalEvent],
    capacity: usize,
) -> RuntimeResult<()> {
    let available = capacity
        .checked_sub(stored.len())
        .ok_or(RuntimeError::JournalFull { capacity })?;
    if events.len() > available {
        return Err(RuntimeError::JournalFull { capacity });
    }
    stored
        .try_reserve(events.len())
        .map_err(|_| RuntimeError::JournalFull { capacity })
}

impl Default for VolatileRuntimeJournal {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuntimeJournalConfig {
    profile: DurabilityProfile,
}

impl RuntimeJournalConfig {
    #[must_use]
    pub const fn new(profile: DurabilityProfile) -> Self {
        Self { profile }
    }

    #[must_use]
    pub const fn profile(self) -> DurabilityProfile {
        self.profile
    }

    pub fn shared_journal(
        self,
        journal: Arc<FjallJournal>,
        queue: Arc<JournalWriterQueue>,
    ) -> RuntimeResult<SharedRuntimeJournal> {
        match self.profile {
            DurabilityProfile::Volatile => Ok(VolatileRuntimeJournal::shared()),
            DurabilityProfile::Journaled => Ok(QueuedStorageRuntimeJournal::shared_journaled(
                journal, queue,
            )),
            DurabilityProfile::Strict => Ok(StorageRuntimeJournal::shared_strict(journal)),
            _ => Err(RuntimeError::UnsupportedDurabilityProfile {
                profile_debug: format!("{:?}", self.profile),
            }),
        }
    }

}

impl RuntimeJournal for VolatileRuntimeJournal {
    fn durability_profile(&self) -> Option<DurabilityProfile> {
        Some(DurabilityProfile::Volatile)
    }

    fn append(&self, event: RuntimeJournalEvent) -> RuntimeResult<()> {
        let mut events = self
            .events
            .lock()
            .map_err(|_| crate::RuntimeError::JournalPoisoned)?;
        if events.len() >= self.capacity {
            return Err(RuntimeError::JournalFull {
                capacity: self.capacity,
            });
        }
        Self::reserve_one_event(&mut events, self.capacity)?;
        events.push(event);
        Ok(())
    }

    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        _start_seq: EventSeq,
    ) -> RuntimeResult<()> {
        let mut stored = self
            .events
            .lock()
            .map_err(|_| crate::RuntimeError::JournalPoisoned)?;
        reserve_batch(&mut stored, events, self.capacity)?;
        stored.extend(events.iter().cloned());
        Ok(())
    }

    fn probe(&self) -> RuntimeResult<()> {
        let _guard = self
            .events
            .lock()
            .map_err(|_| crate::RuntimeError::JournalPoisoned)?;
        Ok(())
    }
}

pub struct StorageRuntimeJournal {
    catalog: Option<Arc<vb_storage::executor::ExecutorCatalog>>,
    journal: Arc<FjallJournal>,
    profile: DurabilityProfile,
}
#[derive(Debug, Default)]
pub struct NoopRuntimeJournal;

impl NoopRuntimeJournal {
    #[must_use]
    pub fn shared_for_tests_and_benchmarks() -> SharedRuntimeJournal {
        Arc::new(Self)
    }

    #[must_use]
    pub fn shared() -> SharedRuntimeJournal {
        Self::shared_for_tests_and_benchmarks()
    }
}

impl RuntimeJournal for NoopRuntimeJournal {
    fn durability_profile(&self) -> Option<DurabilityProfile> {
        Some(DurabilityProfile::Volatile)
    }

    fn append(&self, _event: RuntimeJournalEvent) -> RuntimeResult<()> {
        Ok(())
    }

    fn append_sequenced_batch(
        &self,
        _events: &[RuntimeJournalEvent],
        _start_seq: EventSeq,
    ) -> RuntimeResult<()> {
        Ok(())
    }

    fn probe(&self) -> RuntimeResult<()> {
        Ok(())
    }
}
