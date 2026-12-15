//   - `crates/vb_runtime/src/shard/types/runtime_state.rs:3-47`      (`RuntimeState`,
//   - `crates/vb_runtime/src/shard/types/shard.rs:59-82`      (`ShardStatus`,
//   - `crates/vb_runtime/src/shard/types/pending_timer.rs:5-8` (`PendingTimerKind`)
//   - `crates/vb_runtime/src/shard/types/command_queue.rs:1,9-16` (`ShardCommandQueue`,
//   - `crates/vb_runtime/src/shard/timer_wheel.rs:14-130`   (`TimerEntry`,
//   - `crates/vb_core/src/policy.rs:128-132`                     (`RuntimePolicy`)
//   - `crates/vb_runtime/src/admission/parts/chunk_002_records.rs:2-13` (`RunAdmission`)
// DRIFT POLICY: This file MUST be regenerated from the production
//   - `RuntimeEvent` (9-variant enum)                 <- crates/vb_runtime/src/shard/types/runtime_state.rs:20-30
// Production `crates/vb_runtime/src/shard/types/runtime_state.rs:20-30`
//   - `RuntimeEvent::is_terminal()`                   <- crates/vb_runtime/src/shard/types/runtime_state.rs:34-39
//   - `RuntimeEvent::is_resumable()`                  <- crates/vb_runtime/src/shard/types/runtime_state.rs:42-47
//   - `RuntimeState` (5-variant enum)                 <- crates/vb_runtime/src/shard/types/runtime_state.rs:3-9
// Production `crates/vb_runtime/src/shard/types/runtime_state.rs:3-9`
//   - `RuntimeState::is_resumable()`                  <- crates/vb_runtime/src/shard/types/runtime_state.rs:13-15
//   - `ShardStatus` (13-field struct)                 <- crates/vb_runtime/src/shard/types/shard.rs:59-75
// Production `crates/vb_runtime/src/shard/types/shard.rs:59-75`
//   - `ShardHealth` (2-variant enum)                  <- crates/vb_runtime/src/shard/types/shard.rs:79-82
// Production `crates/vb_runtime/src/shard/types/shard.rs:79-82`
//   - `MAX_COMMAND_QUEUE_CAPACITY = 65_536`           <- crates/vb_runtime/src/shard/types/command_queue.rs:1
//   - `ShardCommandQueue` (capacity/depth struct)     <- crates/vb_runtime/src/shard/types/command_queue.rs:9-16
//   - `PendingTimerKind` (2-variant enum)             <- crates/vb_runtime/src/shard/types/pending_timer.rs:5-8
// Production `crates/vb_runtime/src/shard/types/pending_timer.rs:5-8`
//   - `TimerEntry` (4-field struct)                   <- crates/vb_runtime/src/shard/timer_wheel.rs:15-20
//   - `TimerWheel`                                    <- crates/vb_runtime/src/shard/timer_wheel.rs:28-33
//   - `RuntimePolicy` (3 known variants plus mirror fallback)                <- crates/vb_core/src/policy.rs:128-132
// Production `crates/vb_core/src/policy.rs:128-132`
//   - `RunAdmission` (current ten-field admission record with direct Serde encoding)
//                                                    <- crates/vb_runtime/src/admission/parts/chunk_002_records.rs:2-13
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

// Mirror of production `RuntimePolicy` (vb_core/src/policy.rs:128-132)

// `crates/vb_core/src/policy.rs:128-132`. Strict, Journaled and Relaxed
#[derive(Clone, Copy)]
pub enum RuntimePolicy {
    Strict,
    Journaled,
    Relaxed,
    Other,
}

// Mirror of production `RuntimeEvent` (shard/types/runtime_state.rs:20-30)

// `crates/vb_runtime/src/shard/types/runtime_state.rs:20-30`. Discriminant set is
#[derive(Clone, Copy)]
pub enum RuntimeEvent {
    // Production variant 0: `RuntimeEvent::Submit` (types/runtime_state.rs:21).
    Submit,
    // Production variant 1: `RuntimeEvent::Resume` (types/runtime_state.rs:22).
    Resume,
    // Production variant 2: `RuntimeEvent::ResumeRollback` (types/runtime_state.rs:23).
    ResumeRollback,
    // Production variant 3: `RuntimeEvent::DriveContinue` (types/runtime_state.rs:24).
    DriveContinue,
    // Production variant 4: `RuntimeEvent::DriveFinished` (types/runtime_state.rs:25).
    // Marked terminal by `RuntimeEvent::is_terminal()` (types/runtime_state.rs:34-39).
    DriveFinished,
    // Production variant 5: `RuntimeEvent::AwaitAction` (types/runtime_state.rs:26).
    AwaitAction,
    // Production variant 6: `RuntimeEvent::AwaitTimer` (types/runtime_state.rs:27).
    AwaitTimer,
    // Production variant 7: `RuntimeEvent::Fail` (types/runtime_state.rs:28).
    // Marked terminal by `RuntimeEvent::is_terminal()` (types/runtime_state.rs:34-39).
    Fail,
    // Production variant 8: `RuntimeEvent::TerminalRemove` (types/runtime_state.rs:29).
    // Marked terminal by `RuntimeEvent::is_terminal()` (types/runtime_state.rs:34-39).
    TerminalRemove,
}

// `crates/vb_runtime/src/shard/types/runtime_state.rs:34-39`.
#[verifier::external]
pub fn runtime_event_is_terminal(event: RuntimeEvent) -> bool {
    matches!(
        event,
        RuntimeEvent::Fail | RuntimeEvent::TerminalRemove | RuntimeEvent::DriveFinished
    )
}

// `crates/vb_runtime/src/shard/types/runtime_state.rs:42-47`.
#[verifier::external]
pub fn runtime_event_is_resumable(event: RuntimeEvent) -> bool {
    matches!(
        event,
        RuntimeEvent::AwaitAction | RuntimeEvent::AwaitTimer | RuntimeEvent::ResumeRollback
    )
}

// Mirror of production `RuntimeState` (shard/types/runtime_state.rs:3-9)

// `crates/vb_runtime/src/shard/types/runtime_state.rs:3-9`. Discriminant set is
#[derive(Clone, Copy)]
pub enum RuntimeState {
    // Production variant 0: `RuntimeState::Initial` (types/runtime_state.rs:4).
    Initial,
    // Production variant 1: `RuntimeState::Running` (types/runtime_state.rs:5).
    Running,
    // Production variant 2: `RuntimeState::Resumable` (types/runtime_state.rs:6).
    // Marked resumable by `RuntimeState::is_resumable` (types/runtime_state.rs:13-15).
    Resumable,
    // Production variant 3: `RuntimeState::Resuming` (types/runtime_state.rs:7).
    Resuming,
    // Production variant 4: `RuntimeState::Failed` (types/runtime_state.rs:8).
    Failed,
}

// `crates/vb_runtime/src/shard/types/runtime_state.rs:13-15`.
#[verifier::external]
pub fn runtime_state_is_resumable(state: RuntimeState) -> bool {
    matches!(state, RuntimeState::Resumable)
}

// Mirror of production `ShardHealth` (shard/types/shard.rs:79-82)

// `crates/vb_runtime/src/shard/types/shard.rs:79-82`. Discriminant set
#[derive(Clone, Copy)]
pub enum ShardHealth {
    // Production variant 0: `ShardHealth::Running` (types/shard.rs:80).
    Running,
    // Production variant 1: `ShardHealth::ShuttingDown` (types/shard.rs:81).
    ShuttingDown,
}

// Production `crates/vb_core/src/budget/aggregate.rs:43-70`
#[derive(Clone, Copy)]
pub struct AggregateResourceCapacity {
    pub max_steps_executable: u64,
    pub max_action_tickets: u64,
    pub max_parallel_in_flight: u32,
    pub max_gather_pages: u64,
    pub max_gather_items: u64,
    pub max_result_bytes: u64,
    pub max_total_slots_written: u64,
    pub max_timer_entries: u64,
    pub max_trace_events: u64,
    pub max_active_runs: u64,
    pub max_queue_depth: u64,
    pub max_journal_batch_bytes: u64,
    pub max_ipc_payload_bytes: u64,
    pub max_blob_bytes: u64,
    pub max_input_bytes: u64,
    pub max_step_budget_per_tick: u64,
    pub max_transitions_per_tick: u64,
    pub max_open_gates: u64,
    pub max_signal_subscriptions: u64,
    pub max_incident_emissions: u64,
    pub max_transitions: u64,
    pub max_journal_bytes_total: u64,
    pub max_value_store_entries: u64,
    pub max_cost_units: u64,
    pub tenant_quota_cost_units: u64,
    pub global_quota_cost_units: u64,
}

// Production `crates/vb_core/src/budget/aggregate.rs:73-98`
#[derive(Clone, Copy)]
pub struct AggregateResourceUsage {
    pub max_steps_executable: u64,
    pub max_action_tickets: u64,
    pub max_parallel_in_flight: u64,
    pub max_gather_pages: u64,
    pub max_gather_items: u64,
    pub max_result_bytes: u64,
    pub max_total_slots_written: u64,
    pub max_timer_entries: u64,
    pub max_trace_events: u64,
    pub max_active_runs: u64,
    pub max_queue_depth: u64,
    pub max_journal_batch_bytes: u64,
    pub max_ipc_payload_bytes: u64,
    pub max_blob_bytes: u64,
    pub max_input_bytes: u64,
    pub max_step_budget_per_tick: u64,
    pub max_transitions_per_tick: u64,
    pub max_open_gates: u64,
    pub max_signal_subscriptions: u64,
    pub max_incident_emissions: u64,
    pub max_transitions: u64,
    pub max_journal_bytes_total: u64,
    pub max_value_store_entries: u64,
    pub max_cost_units: u64,
}

#[derive(Clone, Copy)]
pub struct ShardStatus {
    pub health: ShardHealth,
    pub running: bool,
    pub shutting_down: bool,
    pub command_queue_depth: usize,
    pub command_queue_capacity: usize,
    pub active_runs: usize,
    /// Current reservations. Graceful shutdown releases these even if run state remains.
    pub active_usage: AggregateResourceUsage,
    /// Shard-local limits, configured independently of the shared cost ledger.
    pub aggregate_capacity: Option<AggregateResourceCapacity>,
    pub max_active_runs: usize,
    pub trace_capacity: usize,
    pub trace_dropped: u64,
    pub step_budget_per_tick: u64,
    pub runtime_policy: RuntimePolicy,
}

// Mirror of production `ShardCommandQueue` (shard/types/command_queue.rs:9-16)

// at `crates/vb_runtime/src/shard/types/command_queue.rs:9-16`.
#[derive(Clone)]
pub struct ShardCommandQueue {
    // Production field (types/command_queue.rs:12): configured queue capacity.
    pub capacity: usize,
    // Production `len` (types/command_queue.rs:90-98): current queue depth.
    pub depth: usize,
}

impl ShardCommandQueue {
    // Production `ShardCommandQueue::len` at types/command_queue.rs:90-98.
    #[verifier::external]
    pub fn len(&self) -> usize {
        self.depth
    }

    // Production `ShardCommandQueue::capacity` at types/command_queue.rs:106-108.
    #[verifier::external]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    // types/command_queue.rs:111-113.
    #[verifier::external]
    pub fn remaining_capacity(&self) -> usize {
        self.capacity.saturating_sub(self.depth)
    }

    // Production `ShardCommandQueue::is_full` at types/command_queue.rs:116-118.
    #[verifier::external]
    pub fn is_full(&self) -> bool {
        self.depth == self.capacity
    }
}


// at `crates/vb_runtime/src/shard/types/pending_timer.rs:5-8`. Discriminant set
#[derive(Clone, Copy)]
pub enum PendingTimerKind {
    // Production variant 0: `PendingTimerKind::Wait` (types/pending_timer.rs:6).
    Wait,
    // Production variant 1: `PendingTimerKind::Ask` (types/pending_timer.rs:7).
    Ask,
}

// `crates/vb_runtime/src/shard/timer_wheel.rs:15-20`.
#[derive(Clone, Copy)]
pub struct TimerEntry {
    // Mirror of production `TimerEntry::kind` (timer_wheel.rs:19).
    pub kind: PendingTimerKind,
}

// at `crates/vb_runtime/src/shard/timer_wheel.rs:28-33`.
#[derive(Clone)]
pub struct TimerWheel {
    pub pending: usize,
    pub kinds: std::collections::HashMap<u64, PendingTimerKind>,
}

impl TimerWheel {
    // Production `TimerWheel::new` at timer_wheel.rs:37-44.
    #[verifier::external]
    pub fn new() -> Self {
        Self {
            pending: 0,
            kinds: std::collections::HashMap::new(),
        }
    }

    // Production `TimerWheel::len` at timer_wheel.rs:123-125.
    #[verifier::external]
    pub fn len(&self) -> usize {
        self.pending
    }

    // Production `TimerWheel::get_kind` at timer_wheel.rs:128-130.
    #[verifier::external]
    pub fn get_kind(&self, run: u64) -> Option<PendingTimerKind> {
        self.kinds.get(&run).copied()
    }

    // Production `TimerWheel::cancel` at timer_wheel.rs:75-86.
    #[verifier::external]
    pub fn cancel(&mut self, run: u64) -> bool {
        if self.kinds.remove(&run).is_some() {
            self.pending = self.pending.saturating_sub(1);
            true
        } else {
            false
        }
    }

    // Production `TimerWheel::fire_expired` at timer_wheel.rs:88-108.
    #[verifier::external]
    pub fn fire_expired(&mut self, _now: u64) -> Vec<TimerEntry> {
        Vec::new()
    }
}

// Mirror of production `RunAdmission` (admission/parts/chunk_002_records.rs:2-13)
// `crates/vb_runtime/src/admission/parts/chunk_002_records.rs:2-13`. Declared here only for
