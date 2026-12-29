pub const MAX_COMMAND_QUEUE_CAPACITY: usize = 65_536;

#[must_use]
pub const fn is_valid_command_queue_capacity(capacity: usize) -> bool {
    crate::shard::helpers::capacity::is_usable(capacity, MAX_COMMAND_QUEUE_CAPACITY)
}


pub struct ShardCommandQueue {
    inner: ArrayQueue<QueuedShardCommand>,
    migration: QueueMigrationState,
    capacity: usize,
    pending: crate::sync::Mutex<IndexMap<RunId, u32>>,
    admitted_depth: crate::sync::Mutex<IndexMap<RunId, u32>>,
    pending_submissions: crate::sync::Mutex<IndexMap<RunId, u32>>,
}

impl ShardCommandQueue {
    pub fn new(capacity: usize) -> RuntimeResult<Self> {
        if !is_valid_command_queue_capacity(capacity) {
            return Err(crate::RuntimeError::CommandQueueCapacityExceeded {
                capacity,
                max: MAX_COMMAND_QUEUE_CAPACITY,
            });
        }
        Ok(Self {
            inner: ArrayQueue::new(capacity),
            migration: QueueMigrationState::try_new(capacity)?,
            capacity,
            pending: crate::sync::Mutex::new(migration_index_buffer(capacity)?),
            admitted_depth: crate::sync::Mutex::new(migration_index_buffer(capacity)?),
            pending_submissions: crate::sync::Mutex::new(migration_index_buffer(capacity)?),
        })
    }

    pub(crate) fn from_config(config: ShardConfig) -> RuntimeResult<Self> {
        Self::new(config.command_queue_capacity)
    }

    fn lock_or_recover<T>(
        pending: &crate::sync::Mutex<IndexMap<RunId, T>>,
    ) -> crate::sync::MutexGuard<'_, IndexMap<RunId, T>> {
        match pending.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    pub fn enqueue(&self, cmd: ShardCommand) -> RuntimeResult<()> {
        self.enqueue_with_limit(cmd, None)
    }

    pub fn enqueue_with_limit(&self, cmd: ShardCommand, limit: Option<u32>) -> RuntimeResult<()> {
        self.enqueue_with_reservation(cmd, limit, None, None)
    }

    #[must_use]
    pub fn pending_for(&self, run: RunId) -> u32 {
        Self::lock_or_recover(&self.pending)
            .get(&run)
            .copied()
            .unwrap_or(0)
    }

    pub(crate) fn holds_submission_of(&self, run: RunId) -> bool {
        Self::lock_or_recover(&self.pending_submissions).contains_key(&run)
    }

    pub fn pop(&self) -> Option<ShardCommand> {
        self.pop_queued().map(|queued| queued.command)
    }

    pub(crate) fn pop_queued(&self) -> Option<QueuedShardCommand> {
        self.require_unfenced().ok()?;
        self.pop_unfenced_queued()
    }

    fn pop_unfenced_queued_observed(
        &self,
        after_raw_pop: impl FnOnce(),
    ) -> Option<QueuedShardCommand> {
        let mut indexes = self.lock_indexes();
        let queued = self.inner.pop()?;
        after_raw_pop();
        indexes.remove_command(&queued.command);
        Some(queued)
    }

    fn pop_unfenced_queued(&self) -> Option<QueuedShardCommand> {
        self.pop_unfenced_queued_observed(|| {})
    }

    #[must_use]
    pub fn len(&self) -> usize {
        if self.migration.fenced {
            self.migration
                .original_len
                .max(self.inner.len().saturating_add(self.migration.stage.len()))
        } else {
            self.inner.len()
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    #[must_use]
    pub fn remaining_capacity(&self) -> usize {
        queue_capacity::remaining(self.capacity, self.len())
    }

    #[must_use]
    pub fn is_full(&self) -> bool {
        queue_capacity::full(self.capacity, self.len())
    }

    #[must_use]
    pub const fn bounded_capacity() -> usize {
        MAX_COMMAND_QUEUE_CAPACITY
    }
}

fn pending_submit_run(command: &ShardCommand) -> Option<RunId> {
    match command {
        ShardCommand::Submit { run, .. }
        | ShardCommand::SubmitWithLifetimeCap { run, .. }
        | ShardCommand::SubmitTenantScoped { run, .. }
        | ShardCommand::SubmitTenantWithInputsAndContracts { run, .. }
        | ShardCommand::SubmitPrePersisted { run, .. }
        | ShardCommand::SubmitWithInputs { run, .. }
        | ShardCommand::SubmitWithContracts { run, .. }
        | ShardCommand::SubmitWithInputsAndContracts { run, .. } => Some(*run),
        ShardCommand::Recover { command }
            if matches!(
                &command.admission,
                RecoveredAdmissionKind::Historical(admission) if admission.budget().is_some()
            ) =>
        {
            Some(command.run)
        }
        _ => None,
    }
}

#[cfg(test)]
include!("migration/pop_critical_section_tests.rs");

#[cfg(test)]
include!("migration/pop_submission_index_tests.rs");
