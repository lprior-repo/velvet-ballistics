//   - `crates/vb_runtime/src/shard/types/runtime_state.rs:3-47`      (RuntimeState, RuntimeEvent)
//   - `crates/vb_runtime/src/shard/types/shard.rs:59-82`      (ShardStatus, ShardHealth)
//   - `crates/vb_runtime/src/shard/types/pending_timer.rs:5-8`, `crates/vb_runtime/src/shard/types/command_queue.rs:1`, `crates/vb_runtime/src/shard/types/command_queue.rs:9-16` (PendingTimerKind,
//   - `crates/vb_runtime/src/shard/timer_wheel.rs:15-130`   (TimerEntry, TimerWheel)
//   - `crates/vb_core/src/policy.rs:128-132`                (RuntimePolicy)
//   - `crates/vb_runtime/src/admission/parts/chunk_002_records.rs:2-13` (RunAdmission)
//   - `MirrorRuntimeEvent` (9-variant enum)            <- crates/vb_runtime/src/shard/types/runtime_state.rs:20-30
//   - `MirrorRuntimeEvent::is_terminal()`              <- crates/vb_runtime/src/shard/types/runtime_state.rs:34-39
//   - `MirrorRuntimeEvent::is_resumable()`             <- crates/vb_runtime/src/shard/types/runtime_state.rs:42-47
//   - `MirrorRuntimeState` (5-variant enum)            <- crates/vb_runtime/src/shard/types/runtime_state.rs:3-9
//   - `MirrorRuntimeState::is_resumable()`             <- crates/vb_runtime/src/shard/types/runtime_state.rs:13-15
//   - `MirrorShardStatus` (13-field struct)            <- crates/vb_runtime/src/shard/types/shard.rs:59-75
//   - `MirrorShardHealth` (2-variant enum)             <- crates/vb_runtime/src/shard/types/shard.rs:79-82
//   - `MirrorTimerWheel::len / get_kind / cancel / fire_expired`
//                                                     <- crates/vb_runtime/src/shard/timer_wheel.rs:123, 128, 75, 88
//   - `MAX_COMMAND_QUEUE_CAPACITY = 65_536`            <- crates/vb_runtime/src/shard/types/command_queue.rs:1
#[path = "extern_ipc_runtime_transitions.rs"]
mod production;

use vstd::prelude::*;

verus! {

// `crates/vb_runtime/src/shard/types/runtime_state.rs:20-30`. Discriminant set is
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MirrorRuntimeEvent {
    // Production variant 0: `RuntimeEvent::Submit` (crates/vb_runtime/src/shard/types/runtime_state.rs:21).
    Submit,
    // Production variant 1: `RuntimeEvent::Resume` (crates/vb_runtime/src/shard/types/runtime_state.rs:22).
    Resume,
    // Production variant 2: `RuntimeEvent::ResumeRollback` (crates/vb_runtime/src/shard/types/runtime_state.rs:23).
    ResumeRollback,
    // Production variant 3: `RuntimeEvent::DriveContinue` (crates/vb_runtime/src/shard/types/runtime_state.rs:24).
    DriveContinue,
    // Production variant 4: `RuntimeEvent::DriveFinished` (crates/vb_runtime/src/shard/types/runtime_state.rs:25).
    // Marked terminal by `RuntimeEvent::is_terminal()` (crates/vb_runtime/src/shard/types/runtime_state.rs:34-39).
    DriveFinished,
    // Production variant 5: `RuntimeEvent::AwaitAction` (crates/vb_runtime/src/shard/types/runtime_state.rs:26).
    AwaitAction,
    // Production variant 6: `RuntimeEvent::AwaitTimer` (crates/vb_runtime/src/shard/types/runtime_state.rs:27).
    AwaitTimer,
    // Production variant 7: `RuntimeEvent::Fail` (crates/vb_runtime/src/shard/types/runtime_state.rs:28).
    // Marked terminal by `RuntimeEvent::is_terminal()` (crates/vb_runtime/src/shard/types/runtime_state.rs:34-39).
    Fail,
    // Production variant 8: `RuntimeEvent::TerminalRemove` (crates/vb_runtime/src/shard/types/runtime_state.rs:29).
    // Marked terminal by `RuntimeEvent::is_terminal()` (crates/vb_runtime/src/shard/types/runtime_state.rs:34-39).
    TerminalRemove,
}

#[allow(non_snake_case)]
pub const MIRROR_RUNTIME_EVENT_SUBMIT_TAG: u8 = 0;

#[allow(non_snake_case)]
pub const MIRROR_RUNTIME_EVENT_RESUME_TAG: u8 = 1;

#[allow(non_snake_case)]
pub const MIRROR_RUNTIME_EVENT_RESUME_ROLLBACK_TAG: u8 = 2;

#[allow(non_snake_case)]
pub const MIRROR_RUNTIME_EVENT_DRIVE_CONTINUE_TAG: u8 = 3;

#[allow(non_snake_case)]
pub const MIRROR_RUNTIME_EVENT_DRIVE_FINISHED_TAG: u8 = 4;

#[allow(non_snake_case)]
pub const MIRROR_RUNTIME_EVENT_AWAIT_ACTION_TAG: u8 = 5;

#[allow(non_snake_case)]
pub const MIRROR_RUNTIME_EVENT_AWAIT_TIMER_TAG: u8 = 6;

#[allow(non_snake_case)]
pub const MIRROR_RUNTIME_EVENT_FAIL_TAG: u8 = 7;

#[allow(non_snake_case)]
pub const MIRROR_RUNTIME_EVENT_TERMINAL_REMOVE_TAG: u8 = 8;

// `crates/vb_runtime/src/shard/types/runtime_state.rs:3-9`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MirrorRuntimeState {
    // Production variant 0: `RuntimeState::Initial` (crates/vb_runtime/src/shard/types/runtime_state.rs:4).
    Initial,
    // Production variant 1: `RuntimeState::Running` (crates/vb_runtime/src/shard/types/runtime_state.rs:5).
    Running,
    // Production variant 2: `RuntimeState::Resumable` (crates/vb_runtime/src/shard/types/runtime_state.rs:6).
    // `is_resumable() == true` (crates/vb_runtime/src/shard/types/runtime_state.rs:13-15).
    Resumable,
    // Production variant 3: `RuntimeState::Resuming` (crates/vb_runtime/src/shard/types/runtime_state.rs:7).
    Resuming,
    // Production variant 4: `RuntimeState::Failed` (crates/vb_runtime/src/shard/types/runtime_state.rs:8).
    Failed,
}

#[allow(non_snake_case)]
pub const MIRROR_RUNTIME_STATE_INITIAL_TAG: u8 = 0;

#[allow(non_snake_case)]
pub const MIRROR_RUNTIME_STATE_RUNNING_TAG: u8 = 1;

#[allow(non_snake_case)]
pub const MIRROR_RUNTIME_STATE_RESUMABLE_TAG: u8 = 2;

#[allow(non_snake_case)]
pub const MIRROR_RUNTIME_STATE_RESUMING_TAG: u8 = 3;

#[allow(non_snake_case)]
pub const MIRROR_RUNTIME_STATE_FAILED_TAG: u8 = 4;

// `crates/vb_runtime/src/shard/types/shard.rs:79-82`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MirrorShardHealth {
    // Production variant 0: `ShardHealth::Running` (crates/vb_runtime/src/shard/types/shard.rs:80).
    Running,
    // Production variant 1: `ShardHealth::ShuttingDown` (crates/vb_runtime/src/shard/types/shard.rs:81).
    ShuttingDown,
}

// `crates/vb_runtime/src/shard/types/shard.rs:59-75`.
pub struct MirrorShardStatus {
    // Production field (crates/vb_runtime/src/shard/types/shard.rs:60): health label.
    pub health: MirrorShardHealth,
    // Production field (crates/vb_runtime/src/shard/types/shard.rs:61): shard can continue ticks.
    pub running: bool,
    // Production field (crates/vb_runtime/src/shard/types/shard.rs:62): graceful shutdown has begun.
    pub shutting_down: bool,
    // Production field (crates/vb_runtime/src/shard/types/shard.rs:63): command queue depth.
    pub command_queue_depth: usize,
    // Production field (crates/vb_runtime/src/shard/types/shard.rs:64): command queue capacity.
    pub command_queue_capacity: usize,
    // Production field (crates/vb_runtime/src/shard/types/shard.rs:65): active runs owned by shard.
    pub active_runs: usize,
    // Current reservations (crates/vb_runtime/src/shard/types/shard.rs:67).
    pub active_usage: production::AggregateResourceUsage,
    // Independent shard ceiling (crates/vb_runtime/src/shard/types/shard.rs:69).
    pub aggregate_capacity: Option<production::AggregateResourceCapacity>,
    // Production field (crates/vb_runtime/src/shard/types/shard.rs:70): active-run ceiling.
    pub max_active_runs: usize,
    // Production field (crates/vb_runtime/src/shard/types/shard.rs:71): trace ring capacity.
    pub trace_capacity: usize,
    // Production field (crates/vb_runtime/src/shard/types/shard.rs:72): trace events dropped on overflow.
    pub trace_dropped: u64,
    // Production field (crates/vb_runtime/src/shard/types/shard.rs:73): max steps attempted per tick.
    pub step_budget_per_tick: u64,
    // Production field (crates/vb_runtime/src/shard/types/shard.rs:74): runtime admission policy.
    pub runtime_policy: production::RuntimePolicy,
}

// Preserve the ledger snapshot without conflating current usage with the
// configured ceiling. This projection operates on the structural mirror.
pub exec fn project_shard_status(status: production::ShardStatus) -> (out: MirrorShardStatus)
    ensures
        out.health == match status.health {
            production::ShardHealth::Running => MirrorShardHealth::Running,
            production::ShardHealth::ShuttingDown => MirrorShardHealth::ShuttingDown,
        },
        out.command_queue_depth == status.command_queue_depth,
        out.command_queue_capacity == status.command_queue_capacity,
        out.active_runs == status.active_runs,
        out.max_active_runs == status.max_active_runs,
        out.trace_capacity == status.trace_capacity,
        out.trace_dropped == status.trace_dropped,
        out.step_budget_per_tick == status.step_budget_per_tick,
        out.runtime_policy == status.runtime_policy,
        out.active_usage == status.active_usage,
        out.aggregate_capacity == status.aggregate_capacity,
        out.running == status.running,
        out.shutting_down == status.shutting_down,
{
    MirrorShardStatus {
        health: match status.health {
            production::ShardHealth::Running => MirrorShardHealth::Running,
            production::ShardHealth::ShuttingDown => MirrorShardHealth::ShuttingDown,
        },
        running: status.running,
        shutting_down: status.shutting_down,
        command_queue_depth: status.command_queue_depth,
        command_queue_capacity: status.command_queue_capacity,
        active_runs: status.active_runs,
        active_usage: status.active_usage,
        aggregate_capacity: status.aggregate_capacity,
        max_active_runs: status.max_active_runs,
        trace_capacity: status.trace_capacity,
        trace_dropped: status.trace_dropped,
        step_budget_per_tick: status.step_budget_per_tick,
        runtime_policy: status.runtime_policy,
    }
}

pub open spec fn none_terminal(state: int) -> bool {
    state == 0
}

pub open spec fn completed_terminal(state: int) -> bool {
    state == 1
}

pub open spec fn cancelled_terminal(state: int) -> bool {
    state == 2
}

pub open spec fn terminal_state(state: int) -> bool {
    completed_terminal(state) || cancelled_terminal(state)
}

// `crates/vb_runtime/src/shard/transitions.rs:33-55`): terminal
pub open spec fn legal_terminal_transition(before: int, after: int) -> bool {
    (none_terminal(before) && terminal_state(after)) || (terminal_state(before) && after == before)
}

// `crates/vb_runtime/src/shard/timer_wheel.rs:75-86`): a terminal
// `crates/vb_runtime/src/shard/transitions_cleanup.rs:21, 42`).
pub open spec fn timer_eligible(run_exists: bool, terminal: int, cancelled: bool) -> bool {
    run_exists && none_terminal(terminal) && !cancelled
}

// `crates/vb_runtime/src/shard/types/shard.rs:62`): when `shutting_down
pub open spec fn admission_open(state: int) -> bool {
    state == 0
}

pub open spec fn shutting_down(state: int) -> bool {
    state == 1
}

pub open spec fn shutdown_closed(state: int) -> bool {
    state == 2
}

pub open spec fn shutdown_state(state: int) -> bool {
    admission_open(state) || shutting_down(state) || shutdown_closed(state)
}

pub open spec fn shutdown_monotone(before: int, after: int) -> bool {
    shutdown_state(before) && shutdown_state(after) && before <= after
}

pub open spec fn event_to_terminal_tag(event: MirrorRuntimeEvent) -> int {
    match event {
        MirrorRuntimeEvent::DriveFinished => 1,
        MirrorRuntimeEvent::TerminalRemove => 1,
        MirrorRuntimeEvent::Fail => 2,
        MirrorRuntimeEvent::Submit => 0,
        MirrorRuntimeEvent::Resume => 0,
        MirrorRuntimeEvent::ResumeRollback => 0,
        MirrorRuntimeEvent::DriveContinue => 0,
        MirrorRuntimeEvent::AwaitAction => 0,
        MirrorRuntimeEvent::AwaitTimer => 0,
    }
}

// crates/vb_runtime/src/shard/types/runtime_state.rs:34-39.
pub open spec fn spec_is_terminal_event(event: MirrorRuntimeEvent) -> bool {
    terminal_state(event_to_terminal_tag(event))
}

// crates/vb_runtime/src/shard/types/runtime_state.rs:13-15.
pub open spec fn spec_is_resumable_state(state: MirrorRuntimeState) -> bool {
    matches!(state, MirrorRuntimeState::Resumable)
}

// `RuntimeEvent::is_resumable` at crates/vb_runtime/src/shard/types/runtime_state.rs:42-47.
pub open spec fn spec_is_resumable_event(event: MirrorRuntimeEvent) -> bool {
    matches!(
        event,
        MirrorRuntimeEvent::AwaitAction
            | MirrorRuntimeEvent::AwaitTimer
            | MirrorRuntimeEvent::ResumeRollback
    )
}

// `crates/vb_runtime/src/shard/types/runtime_state.rs:34-39`:
#[verifier::external]
pub exec fn mirror_runtime_event_is_terminal(event: MirrorRuntimeEvent) -> bool {
    matches!(
        event,
        MirrorRuntimeEvent::Fail
            | MirrorRuntimeEvent::TerminalRemove
            | MirrorRuntimeEvent::DriveFinished
    )
}

// `crates/vb_runtime/src/shard/types/runtime_state.rs:42-47`.
#[verifier::external]
pub exec fn mirror_runtime_event_is_resumable(event: MirrorRuntimeEvent) -> bool {
    matches!(
        event,
        MirrorRuntimeEvent::AwaitAction
            | MirrorRuntimeEvent::AwaitTimer
            | MirrorRuntimeEvent::ResumeRollback
    )
}

// `crates/vb_runtime/src/shard/types/runtime_state.rs:13-15`.
#[verifier::external]
pub exec fn mirror_runtime_state_is_resumable(state: MirrorRuntimeState) -> bool {
    matches!(state, MirrorRuntimeState::Resumable)
}

// `crates/vb_runtime/src/shard/types/runtime_state.rs:34-39`.
pub assume_specification[ mirror_runtime_event_is_terminal ](event: MirrorRuntimeEvent) -> (r: bool)
    ensures
        r == spec_is_terminal_event(event),
;

// `crates/vb_runtime/src/shard/types/runtime_state.rs:42-47`.
pub assume_specification[ mirror_runtime_event_is_resumable ](event: MirrorRuntimeEvent) -> (r:
    bool)
    ensures
        r == spec_is_resumable_event(event),
;

// `crates/vb_runtime/src/shard/types/runtime_state.rs:13-15`.
pub assume_specification[ mirror_runtime_state_is_resumable ](state: MirrorRuntimeState) -> (r:
    bool)
    ensures
        r == spec_is_resumable_state(state),
;

pub exec fn mirror_runtime_event_is_terminal_witness(event: MirrorRuntimeEvent) -> (r: bool)
    ensures
        r == spec_is_terminal_event(event),
{
    let r = mirror_runtime_event_is_terminal(event);
    r
}

pub exec fn mirror_runtime_event_is_resumable_witness(event: MirrorRuntimeEvent) -> (r: bool)
    ensures
        r == spec_is_resumable_event(event),
{
    let r = mirror_runtime_event_is_resumable(event);
    r
}

pub exec fn mirror_runtime_state_is_resumable_witness(state: MirrorRuntimeState) -> (r: bool)
    ensures
        r == spec_is_resumable_state(state),
{
    let r = mirror_runtime_state_is_resumable(state);
    r
}

pub proof fn single_terminal_winner(before: int, after: int)
    requires
        legal_terminal_transition(before, after),
        terminal_state(before),
    ensures
        after == before,
{
    assert(legal_terminal_transition(before, after));
    let first_disjunct = none_terminal(before) && terminal_state(after);
    let second_disjunct = terminal_state(before) && (after == before);
    assert(legal_terminal_transition(before, after) == (first_disjunct || second_disjunct));
    assert(terminal_state(before));
    assert(!none_terminal(before));
    assert(!first_disjunct);
    assert(second_disjunct);
    assert(after == before);
}

pub proof fn stale_terminal_event_rejected(before: int)
    requires
        terminal_state(before),
    ensures
        legal_terminal_transition(before, before),
{
    assert(terminal_state(before));
    assert(terminal_state(before) && (before == before));
    assert(legal_terminal_transition(before, before));
}

pub proof fn none_to_terminal_legal(before: int, after: int)
    requires
        none_terminal(before),
        terminal_state(after),
    ensures
        legal_terminal_transition(before, after),
{
    assert(none_terminal(before));
    assert(terminal_state(after));
    assert(none_terminal(before) && terminal_state(after));
    assert(legal_terminal_transition(before, after));
}

pub proof fn terminal_to_distinct_terminal_illegal(before: int, after: int)
    requires
        terminal_state(before),
        terminal_state(after),
        before != after,
    ensures
        !legal_terminal_transition(before, after),
{
    assert(terminal_state(before));
    assert(!none_terminal(before));
    assert(!(after == before));
    assert(!(terminal_state(before) && (after == before)));
    assert(!(none_terminal(before) && terminal_state(after)));
    assert(!legal_terminal_transition(before, after));
}

pub proof fn timer_requires_eligible_run(run_exists: bool, terminal: int, cancelled: bool)
    requires
        timer_eligible(run_exists, terminal, cancelled),
    ensures
        run_exists,
        none_terminal(terminal),
        !cancelled,
{
    assert(timer_eligible(run_exists, terminal, cancelled));
    assert(run_exists && none_terminal(terminal) && !cancelled);
    assert(run_exists);
    assert(none_terminal(terminal));
    assert(!cancelled);
}

pub proof fn timer_cannot_mutate_terminal_state(terminal: int, cancelled: bool)
    requires
        terminal_state(terminal),
    ensures
        !timer_eligible(true, terminal, cancelled),
{
    assert(terminal_state(terminal));
    assert(!none_terminal(terminal));
    assert(!(true && none_terminal(terminal) && !cancelled));
    assert(!timer_eligible(true, terminal, cancelled));
}

pub proof fn timer_cannot_mutate_cancelled_state(run_exists: bool, terminal: int)
    requires
        run_exists,
        terminal_state(terminal),
    ensures
        !timer_eligible(run_exists, terminal, true),
{
    assert(terminal_state(terminal));
    assert(!none_terminal(terminal));
    assert(!(run_exists && none_terminal(terminal) && !true));
    assert(!timer_eligible(run_exists, terminal, true));
}

pub proof fn timer_eligible_iff(run_exists: bool, terminal: int, cancelled: bool)
    requires
        run_exists,
        none_terminal(terminal),
        !cancelled,
    ensures
        timer_eligible(run_exists, terminal, cancelled),
{
    assert(run_exists && none_terminal(terminal) && !cancelled);
    assert(timer_eligible(run_exists, terminal, cancelled));
}

pub proof fn shutdown_monotonic(before: int, after: int)
    requires
        shutdown_monotone(before, after),
    ensures
        before <= after,
        shutdown_state(before),
        shutdown_state(after),
{
    assert(shutdown_monotone(before, after));
    assert(shutdown_state(before));
    assert(shutdown_state(after));
    assert(before <= after);
}

pub proof fn reject_submit_after_shutdown_boundary(state: int)
    requires
        shutting_down(state) || shutdown_closed(state),
    ensures
        !admission_open(state),
{
    assert(state == 1 || state == 2);
    assert(!(state == 0));
    assert(!admission_open(state));
}

pub proof fn admission_open_state(state: int)
    requires
        admission_open(state),
    ensures
        !shutting_down(state),
        !shutdown_closed(state),
{
    assert(state == 0);
    assert(state != 1);
    assert(state != 2);
    assert(!shutting_down(state));
    assert(!shutdown_closed(state));
}

// true` (production: crates/vb_runtime/src/shard/types/runtime_state.rs:34-39).
pub proof fn bridge_drive_finished_is_completed_terminal()
    ensures
        spec_is_terminal_event(MirrorRuntimeEvent::DriveFinished),
        event_to_terminal_tag(MirrorRuntimeEvent::DriveFinished) == 1,
{
    assert(event_to_terminal_tag(MirrorRuntimeEvent::DriveFinished) == 1);
    assert(terminal_state(1));
    assert(spec_is_terminal_event(MirrorRuntimeEvent::DriveFinished));
}

// (production: crates/vb_runtime/src/shard/types/runtime_state.rs:34-39).
pub proof fn bridge_fail_is_cancelled_terminal()
    ensures
        spec_is_terminal_event(MirrorRuntimeEvent::Fail),
        event_to_terminal_tag(MirrorRuntimeEvent::Fail) == 2,
{
    assert(event_to_terminal_tag(MirrorRuntimeEvent::Fail) == 2);
    assert(terminal_state(2));
    assert(spec_is_terminal_event(MirrorRuntimeEvent::Fail));
}

// true` (production: crates/vb_runtime/src/shard/types/runtime_state.rs:34-39).
pub proof fn bridge_terminal_remove_is_completed_terminal()
    ensures
        spec_is_terminal_event(MirrorRuntimeEvent::TerminalRemove),
        event_to_terminal_tag(MirrorRuntimeEvent::TerminalRemove) == 1,
{
    assert(event_to_terminal_tag(MirrorRuntimeEvent::TerminalRemove) == 1);
    assert(terminal_state(1));
    assert(spec_is_terminal_event(MirrorRuntimeEvent::TerminalRemove));
}

// AwaitTimer` (production: crates/vb_runtime/src/shard/types/runtime_state.rs:34-39).
pub proof fn bridge_submit_is_none_terminal()
    ensures
        !spec_is_terminal_event(MirrorRuntimeEvent::Submit),
        event_to_terminal_tag(MirrorRuntimeEvent::Submit) == 0,
{
    assert(event_to_terminal_tag(MirrorRuntimeEvent::Submit) == 0);
    assert(!terminal_state(0));
    assert(!spec_is_terminal_event(MirrorRuntimeEvent::Submit));
}

pub proof fn bridge_drive_continue_is_none_terminal()
    ensures
        !spec_is_terminal_event(MirrorRuntimeEvent::DriveContinue),
        event_to_terminal_tag(MirrorRuntimeEvent::DriveContinue) == 0,
{
    assert(event_to_terminal_tag(MirrorRuntimeEvent::DriveContinue) == 0);
    assert(!spec_is_terminal_event(MirrorRuntimeEvent::DriveContinue));
}

// (production: crates/vb_runtime/src/shard/types/runtime_state.rs:13-15).
pub proof fn bridge_resumable_state()
    ensures
        spec_is_resumable_state(MirrorRuntimeState::Resumable),
{
    assert(spec_is_resumable_state(MirrorRuntimeState::Resumable));
}

pub proof fn bridge_running_state_not_resumable()
    ensures
        !spec_is_resumable_state(MirrorRuntimeState::Running),
{
    assert(!spec_is_resumable_state(MirrorRuntimeState::Running));
}

pub proof fn bridge_failed_state_not_resumable()
    ensures
        !spec_is_resumable_state(MirrorRuntimeState::Failed),
{
    assert(!spec_is_resumable_state(MirrorRuntimeState::Failed));
}

pub proof fn bridge_await_action_is_resumable_event()
    ensures
        spec_is_resumable_event(MirrorRuntimeEvent::AwaitAction),
{
    assert(spec_is_resumable_event(MirrorRuntimeEvent::AwaitAction));
}

pub proof fn bridge_await_timer_is_resumable_event()
    ensures
        spec_is_resumable_event(MirrorRuntimeEvent::AwaitTimer),
{
    assert(spec_is_resumable_event(MirrorRuntimeEvent::AwaitTimer));
}

pub proof fn bridge_resume_rollback_is_resumable_event()
    ensures
        spec_is_resumable_event(MirrorRuntimeEvent::ResumeRollback),
{
    assert(spec_is_resumable_event(MirrorRuntimeEvent::ResumeRollback));
}

//   - `crates/vb_runtime/src/shard/types/runtime_state.rs:34-39`  (RuntimeEvent::is_terminal)
//   - `crates/vb_runtime/src/shard/types/runtime_state.rs:42-47`  (RuntimeEvent::is_resumable)
//   - `crates/vb_runtime/src/shard/types/runtime_state.rs:13-15`  (RuntimeState::is_resumable)
// `crates/vb_runtime/src/shard/types/runtime_state.rs:34-39`) with the
pub fn production_runtime_event_is_terminal_exec_fail() -> (r: bool)
    ensures
        r == true,
{
    // `runtime_event_is_terminal` `production_inner/ipc_runtime_transitions_production.rs:75-80` is
    let r = production::runtime_event_is_terminal(production::RuntimeEvent::Fail);
    r
}

pub fn production_runtime_event_is_terminal_exec_resume() -> (r: bool)
    ensures
        r == false,
{
    let r = production::runtime_event_is_terminal(production::RuntimeEvent::Resume);
    r
}

pub fn production_runtime_event_is_resumable_exec_await_action() -> (r: bool)
    ensures
        r == true,
{
    let r = production::runtime_event_is_resumable(production::RuntimeEvent::AwaitAction);
    r
}

pub fn production_runtime_event_is_resumable_exec_fail() -> (r: bool)
    ensures
        r == false,
{
    let r = production::runtime_event_is_resumable(production::RuntimeEvent::Fail);
    r
}

pub fn production_runtime_state_is_resumable_exec_resumable() -> (r: bool)
    ensures
        r == true,
{
    let r = production::runtime_state_is_resumable(production::RuntimeState::Resumable);
    r
}

pub fn production_runtime_state_is_resumable_exec_failed() -> (r: bool)
    ensures
        r == false,
{
    let r = production::runtime_state_is_resumable(production::RuntimeState::Failed);
    r
}

// `crates/vb_runtime/src/shard/types/runtime_state.rs:34-39`.
pub assume_specification[ production::runtime_event_is_terminal ](
    event: production::RuntimeEvent,
) -> (r: bool)
    ensures
        r
            == matches!(
            event,
            production::RuntimeEvent::Fail
                | production::RuntimeEvent::TerminalRemove
                | production::RuntimeEvent::DriveFinished
        ),
;

// `crates/vb_runtime/src/shard/types/runtime_state.rs:42-47`.
pub assume_specification[ production::runtime_event_is_resumable ](
    event: production::RuntimeEvent,
) -> (r: bool)
    ensures
        r
            == matches!(
            event,
            production::RuntimeEvent::AwaitAction
                | production::RuntimeEvent::AwaitTimer
                | production::RuntimeEvent::ResumeRollback
        ),
;

// `crates/vb_runtime/src/shard/types/runtime_state.rs:13-15`.
pub assume_specification[ production::runtime_state_is_resumable ](
    state: production::RuntimeState,
) -> (r: bool)
    ensures
        r == matches!(state, production::RuntimeState::Resumable),
;

fn main() {
}

} // verus!
