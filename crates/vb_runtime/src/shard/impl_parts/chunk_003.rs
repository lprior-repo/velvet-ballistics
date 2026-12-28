use crate::shard::types::{is_valid_step_budget_per_tick, is_valid_trace_capacity};

impl ShardConfig {
    pub fn new(
        command_queue_capacity: usize,
        trace_capacity: usize,
        step_budget_per_tick: u64,
        max_active_runs: usize,
        max_open_gates: usize,
        policy: vb_core::policy::RuntimePolicy,
    ) -> RuntimeResult<Self> {
        validate_command_queue_capacity(command_queue_capacity)?;
        validate_runtime_capacities(
            trace_capacity,
            step_budget_per_tick,
            max_active_runs,
            max_open_gates,
        )?;
        Ok(Self {
            command_queue_capacity,
            trace_capacity,
            step_budget_per_tick,
            max_active_runs,
            max_open_gates,
            policy,
        })
    }
}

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
