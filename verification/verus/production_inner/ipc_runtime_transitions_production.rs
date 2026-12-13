//   - `crates/vb_runtime/src/shard/types/runtime_state.rs:3-47`      (`RuntimeState`,
//   - `crates/vb_runtime/src/shard/types/shard.rs:49-68`      (`ShardStatus`,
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
//   - `ShardStatus` (11-field struct)                 <- crates/vb_runtime/src/shard/types/shard.rs:49-61
// Production `crates/vb_runtime/src/shard/types/shard.rs:49-61`
//   - `ShardHealth` (2-variant enum)                  <- crates/vb_runtime/src/shard/types/shard.rs:65-68
// Production `crates/vb_runtime/src/shard/types/shard.rs:65-68`
//   - `MAX_COMMAND_QUEUE_CAPACITY = 65_536`           <- crates/vb_runtime/src/shard/types/command_queue.rs:1
//   - `ShardCommandQueue` (capacity/depth struct)     <- crates/vb_runtime/src/shard/types/command_queue.rs:9-16
//   - `PendingTimerKind` (2-variant enum)             <- crates/vb_runtime/src/shard/types/pending_timer.rs:5-8
// Production `crates/vb_runtime/src/shard/types/pending_timer.rs:5-8`
//   - `TimerEntry` (4-field struct)                   <- crates/vb_runtime/src/shard/timer_wheel.rs:15-20
//   - `TimerWheel`                                    <- crates/vb_runtime/src/shard/timer_wheel.rs:28-31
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

// Mirror of production `ShardHealth` (shard/types/shard.rs:65-68)

// `crates/vb_runtime/src/shard/types/shard.rs:65-68`. Discriminant set
#[derive(Clone, Copy)]
pub enum ShardHealth {
    // Production variant 0: `ShardHealth::Running` (types/shard.rs:66).
    Running,
    // Production variant 1: `ShardHealth::ShuttingDown` (types/shard.rs:67).
    ShuttingDown,
}

// Mirror of production `ShardStatus` (shard/types/shard.rs:49-61)

// `crates/vb_runtime/src/shard/types/shard.rs:49-61`. Field names and
#[derive(Clone, Copy)]
pub struct ShardStatus {
    // Production field (types/shard.rs:50).
    pub health: ShardHealth,
    // Production field (types/shard.rs:51).
    pub running: bool,
    // Production field (types/shard.rs:52).
    pub shutting_down: bool,
    // Production field (types/shard.rs:53).
    pub command_queue_depth: usize,
    // Production field (types/shard.rs:54).
    pub command_queue_capacity: usize,
    // Production field (types/shard.rs:55).
    pub active_runs: usize,
    // Production field (types/shard.rs:56).
    pub max_active_runs: usize,
    // Production field (types/shard.rs:57).
    pub trace_capacity: usize,
    // Production field (types/shard.rs:58).
    pub trace_dropped: u64,
    // Production field (types/shard.rs:59).
    pub step_budget_per_tick: u64,
    // Production field (types/shard.rs:60).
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

// at `crates/vb_runtime/src/shard/timer_wheel.rs:28-31`.
#[derive(Clone)]
pub struct TimerWheel {
    pub pending: usize,
    pub kinds: std::collections::HashMap<u64, PendingTimerKind>,
}

impl TimerWheel {
    // Production `TimerWheel::new` at timer_wheel.rs:36-40.
    #[verifier::external]
    pub fn new() -> Self {
        Self {
            pending: 0,
            kinds: std::collections::HashMap::new(),
        }
    }

    // Production `TimerWheel::len` at timer_wheel.rs:117-119.
    #[verifier::external]
    pub fn len(&self) -> usize {
        self.pending
    }

    // Production `TimerWheel::get_kind` at timer_wheel.rs:122-124.
    #[verifier::external]
    pub fn get_kind(&self, run: u64) -> Option<PendingTimerKind> {
        self.kinds.get(&run).copied()
    }

    // Production `TimerWheel::cancel` at timer_wheel.rs:74-82.
    #[verifier::external]
    pub fn cancel(&mut self, run: u64) -> bool {
        if self.kinds.remove(&run).is_some() {
            self.pending = self.pending.saturating_sub(1);
            true
        } else {
            false
        }
    }

    // Production `TimerWheel::fire_expired` at timer_wheel.rs:87-103.
    #[verifier::external]
    pub fn fire_expired(&mut self, _now: u64) -> Vec<TimerEntry> {
        Vec::new()
    }
}

// Mirror of production `RunAdmission` (admission/parts/chunk_002_records.rs:2-13)
// `crates/vb_runtime/src/admission/parts/chunk_002_records.rs:2-13`. Declared here only for
