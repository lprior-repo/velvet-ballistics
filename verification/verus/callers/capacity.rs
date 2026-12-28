const CALLS: [&str; 2] = ["capacity::is_usable", "capacity::moves_on"];

#[path = "crates/vb_runtime/src/shard/types/command_queue.rs"]
mod command_queue {

pub const fn is_valid_command_queue_capacity(capacity: usize) -> bool {
    crate::shard::helpers::capacity::is_usable(capacity, MAX_COMMAND_QUEUE_CAPACITY)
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
}
}

#[path = "crates/vb_runtime/src/shard/types/migration/custody_stage.rs"]
mod custody_stage {
impl<T> MigrationCustody<T> {
    pub(crate) fn try_new(limit: usize, maximum: usize) -> Result<Self, StageCreateError> {
        if !crate::shard::helpers::capacity::is_usable(limit, maximum) {
            return Err(StageCreateError::InvalidCapacity);
        }
        let mut entries = VecDeque::new();
        entries
            .try_reserve_exact(limit)
            .map_err(|_| StageCreateError::Allocation)?;
        Ok(Self {
            entries,
            limit,
            in_flight: None,
        })
    }
}
}

#[path = "crates/vb_runtime/src/shard/types/shard.rs"]
mod shard {

pub const fn is_valid_trace_capacity(capacity: usize) -> bool {
    crate::shard::helpers::capacity::is_usable(capacity, usize::MAX)
}

pub const fn is_valid_step_budget_per_tick(budget: u64) -> bool {
    crate::shard::helpers::capacity::moves_on(budget)
}
}

#[path = "crates/vb_runtime/src/shard/impl_parts/chunk_003.rs"]
mod chunk_003 {

pub(crate) fn validate_command_queue_capacity(capacity: usize) -> RuntimeResult<()> {
    if !is_valid_command_queue_capacity(capacity) {
        return Err(RuntimeError::CommandQueueCapacityExceeded {
            capacity,
            max: MAX_COMMAND_QUEUE_CAPACITY,
        });
    }
    Ok(())
}

fn validate_runtime_capacities(
    trace_capacity: usize,
    step_budget_per_tick: u64,
    max_active_runs: usize,
    max_open_gates: usize,
) -> RuntimeResult<()> {
    if !is_valid_trace_capacity(trace_capacity) {
        return Err(RuntimeError::UnsupportedOperation {
            operation: "trace_capacity_zero",
        });
    }
    if !is_valid_step_budget_per_tick(step_budget_per_tick) {
        return Err(RuntimeError::UnsupportedOperation {
            operation: "step_budget_per_tick_zero",
        });
    }
    if !crate::shard::helpers::capacity::is_usable(max_active_runs, usize::MAX) {
        return Err(RuntimeError::ActiveRunCapacityZero);
    }
    if !crate::shard::helpers::capacity::is_usable(max_open_gates, usize::MAX) {
        return Err(RuntimeError::OpenGateCapacityZero);
    }
    Ok(())
}
}
