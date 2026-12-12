#[path = "extern_ipc_runtime_transitions.rs"]
mod production;

use vstd::prelude::*;

verus! {

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MirrorRuntimeEvent {
    Submit,
    Resume,
    ResumeRollback,
    DriveContinue,
    DriveFinished,
    AwaitAction,
    AwaitTimer,
    Fail,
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MirrorRuntimeState {
    Initial,
    Running,
    Resumable,
    Resuming,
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MirrorShardHealth {
    Running,
    ShuttingDown,
}

pub struct MirrorShardStatus {
    pub health: MirrorShardHealth,
    pub running: bool,
    pub shutting_down: bool,
    pub command_queue_depth: usize,
    pub command_queue_capacity: usize,
    pub active_runs: usize,
    pub max_active_runs: usize,
    pub trace_capacity: usize,
    pub trace_dropped: u64,
    pub step_budget_per_tick: u64,
    pub runtime_policy: u8,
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

pub open spec fn legal_terminal_transition(before: int, after: int) -> bool {
    (none_terminal(before) && terminal_state(after)) || (terminal_state(before) && after == before)
}

pub open spec fn timer_eligible(run_exists: bool, terminal: int, cancelled: bool) -> bool {
    run_exists && none_terminal(terminal) && !cancelled
}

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

pub open spec fn spec_is_terminal_event(event: MirrorRuntimeEvent) -> bool {
    terminal_state(event_to_terminal_tag(event))
}

pub open spec fn spec_is_resumable_state(state: MirrorRuntimeState) -> bool {
    matches!(state, MirrorRuntimeState::Resumable)
}

pub open spec fn spec_is_resumable_event(event: MirrorRuntimeEvent) -> bool {
    matches!(
        event,
        MirrorRuntimeEvent::AwaitAction
            | MirrorRuntimeEvent::AwaitTimer
            | MirrorRuntimeEvent::ResumeRollback
    )
}

#[verifier::external]
pub exec fn mirror_runtime_event_is_terminal(event: MirrorRuntimeEvent) -> bool {
    matches!(
        event,
        MirrorRuntimeEvent::Fail
            | MirrorRuntimeEvent::TerminalRemove
            | MirrorRuntimeEvent::DriveFinished
    )
}

#[verifier::external]
pub exec fn mirror_runtime_event_is_resumable(event: MirrorRuntimeEvent) -> bool {
    matches!(
        event,
        MirrorRuntimeEvent::AwaitAction
            | MirrorRuntimeEvent::AwaitTimer
            | MirrorRuntimeEvent::ResumeRollback
    )
}

#[verifier::external]
pub exec fn mirror_runtime_state_is_resumable(state: MirrorRuntimeState) -> bool {
    matches!(state, MirrorRuntimeState::Resumable)
}

pub assume_specification[ mirror_runtime_event_is_terminal ](event: MirrorRuntimeEvent) -> (r: bool)
    ensures
        r == spec_is_terminal_event(event),
;

pub assume_specification[ mirror_runtime_event_is_resumable ](event: MirrorRuntimeEvent) -> (r:
    bool)
    ensures
        r == spec_is_resumable_event(event),
;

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

pub proof fn bridge_drive_finished_is_completed_terminal()
    ensures
        spec_is_terminal_event(MirrorRuntimeEvent::DriveFinished),
        event_to_terminal_tag(MirrorRuntimeEvent::DriveFinished) == 1,
{
    assert(event_to_terminal_tag(MirrorRuntimeEvent::DriveFinished) == 1);
    assert(terminal_state(1));
    assert(spec_is_terminal_event(MirrorRuntimeEvent::DriveFinished));
}

pub proof fn bridge_fail_is_cancelled_terminal()
    ensures
        spec_is_terminal_event(MirrorRuntimeEvent::Fail),
        event_to_terminal_tag(MirrorRuntimeEvent::Fail) == 2,
{
    assert(event_to_terminal_tag(MirrorRuntimeEvent::Fail) == 2);
    assert(terminal_state(2));
    assert(spec_is_terminal_event(MirrorRuntimeEvent::Fail));
}

pub proof fn bridge_terminal_remove_is_completed_terminal()
    ensures
        spec_is_terminal_event(MirrorRuntimeEvent::TerminalRemove),
        event_to_terminal_tag(MirrorRuntimeEvent::TerminalRemove) == 1,
{
    assert(event_to_terminal_tag(MirrorRuntimeEvent::TerminalRemove) == 1);
    assert(terminal_state(1));
    assert(spec_is_terminal_event(MirrorRuntimeEvent::TerminalRemove));
}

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

pub fn production_runtime_event_is_terminal_exec_fail() -> (r: bool)
    ensures
        r == true,
{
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

pub assume_specification[ production::runtime_state_is_resumable ](
    state: production::RuntimeState,
) -> (r: bool)
    ensures
        r == matches!(state, production::RuntimeState::Resumable),
;

fn main() {
}

}
