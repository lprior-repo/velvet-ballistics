#![forbid(unsafe_code)]

use vb_core::ids::StepIdx;
use vb_core::workflow::CompiledNodeKind;

use crate::shard::boundary_kernel::{self, Awaited, Pause, TimedStep, TimerUse};
use crate::shard::types::{PendingTimer, PendingTimerKind};
use crate::{RuntimeError, RuntimeResult};

pub fn timer_registration_required(state: &crate::shard::types::RunState, step: StepIdx) -> bool {
    let awaited = match state.workflow.node(step).map(|node| &node.kind) {
        Some(CompiledNodeKind::WaitUntil { .. }) => Awaited::Time,
        Some(CompiledNodeKind::WaitEvent { timeout_slot, .. }) => Awaited::Event {
            may_time_out: timeout_slot.slot().is_some(),
        },
        Some(CompiledNodeKind::Ask { timeout_slot, .. }) => Awaited::Answer {
            may_time_out: timeout_slot.slot().is_some(),
        },
        _ => Awaited::Nothing,
    };
    boundary_kernel::needs_timer(awaited)
}

pub fn advance_after_timer_fire(
    state: &mut crate::shard::types::RunState,
    timer: PendingTimer,
) -> RuntimeResult<()> {
    validate_timer_fire(state, timer)?;
    if timer.kind != PendingTimerKind::Wait
        || state
            .workflow
            .node(timer.step)
            .is_some_and(|node| matches!(node.kind, CompiledNodeKind::Do { .. }))
    {
        return Err(RuntimeError::InvalidTimerFire);
    }
    let next = timer_next_step(state, timer.step)?;
    state
        .frame
        .mark_running(timer.step)
        .map_err(|_| RuntimeError::InvalidTimerFire)?;
    state
        .frame
        .mark_succeeded(timer.step)
        .map_err(|_| RuntimeError::InvalidTimerFire)?;
    state
        .frame
        .set_pc(next)
        .map_err(|_| RuntimeError::InvalidTimerFire)?;
    Ok(())
}

/// A wait node with no successor cannot be advanced. Replay refuses such a
/// step, so the live shard must fail the run rather than retry the fire.
pub fn wait_fire_without_successor(
    state: &crate::shard::types::RunState,
    timer: PendingTimer,
) -> bool {
    state.workflow.node(timer.step).is_some_and(|node| {
        boundary_kernel::timer_ends_run(timer_use(timer.kind), timed_step(node))
    })
}

pub(crate) fn wait_without_successor(
    state: &crate::shard::types::RunState,
    step: vb_core::ids::StepIdx,
) -> bool {
    state
        .workflow
        .node(step)
        .is_some_and(|node| boundary_kernel::timer_ends_run(TimerUse::Wait, timed_step(node)))
}

pub fn validate_timer_fire(
    state: &crate::shard::types::RunState,
    timer: PendingTimer,
) -> RuntimeResult<()> {
    let node = state
        .workflow
        .node(timer.step)
        .ok_or(RuntimeError::InvalidTimerFire)?;
    boundary_kernel::timer_may_fire(
        timer_use(timer.kind),
        timed_step(node),
        timer.step.get(),
        state.frame.pc().get(),
        pause_at(state, timer.step),
    )
    .then_some(())
    .ok_or(RuntimeError::InvalidTimerFire)
}

pub(crate) fn timed_step(node: &vb_core::workflow::CompiledNode) -> TimedStep {
    match &node.kind {
        CompiledNodeKind::WaitUntil { .. } | CompiledNodeKind::WaitEvent { .. } => {
            TimedStep::Wait {
                followed: node.routing.next.step().is_some(),
            }
        }
        CompiledNodeKind::Ask { timeout_slot, .. } => TimedStep::Ask {
            may_time_out: timeout_slot.slot().is_some(),
        },
        CompiledNodeKind::Do { .. } => TimedStep::Action {
            delays_retry: node.retry.is_some_and(|policy| policy.delay_ms > 0),
        },
        _ => TimedStep::Other,
    }
}

pub(crate) fn timer_use(kind: PendingTimerKind) -> TimerUse {
    match kind {
        PendingTimerKind::Wait => TimerUse::Wait,
        PendingTimerKind::Ask => TimerUse::Ask,
    }
}

pub(crate) fn pause_at(state: &crate::shard::types::RunState, step: StepIdx) -> Pause {
    match state.frame.step_state(step) {
        Ok(vb_core::StepState::Asking) => Pause::Asking,
        Ok(vb_core::StepState::Waiting) => Pause::Waiting,
        _ => Pause::Other,
    }
}
fn timer_next_step(state: &crate::shard::types::RunState, step: StepIdx) -> RuntimeResult<StepIdx> {
    state
        .workflow
        .node(step)
        .and_then(|node| node.routing.next.step())
        .ok_or(RuntimeError::InvalidTimerFire)
}

pub fn wall_clock_millis_since_epoch() -> Option<u64> {
    #[cfg(any(test, feature = "test-util"))]
    if let Some(millis) = test_wall_clock_millis() {
        return millis;
    }
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|duration| u64::try_from(duration.as_millis()).ok())
}

pub fn submission_time() -> RuntimeResult<u64> {
    wall_clock_millis_since_epoch().ok_or_else(clock_unavailable)
}

#[cold]
fn clock_unavailable() -> RuntimeError {
    RuntimeError::Core {
        source: Box::new(vb_core::errors::CoreError::InternalInvariantViolation {
            reason: "wall_clock_unavailable".into(),
        }),
    }
}

#[cfg(any(test, feature = "test-util"))]
thread_local! {
    static TEST_WALL_CLOCK_MILLIS: core::cell::Cell<Option<Option<u64>>> =
        const { core::cell::Cell::new(None) };
}

#[cfg(any(test, feature = "test-util"))]
fn test_wall_clock_millis() -> Option<Option<u64>> {
    TEST_WALL_CLOCK_MILLIS.with(|cell| cell.get())
}

#[cfg(test)]
pub(crate) fn install_wall_clock_millis_for_test(millis: u64) {
    TEST_WALL_CLOCK_MILLIS.with(|cell| cell.set(Some(Some(millis))));
}

#[cfg(test)]
pub(crate) fn install_wall_clock_unavailable_for_test() {
    TEST_WALL_CLOCK_MILLIS.with(|cell| cell.set(Some(None)));
}

#[cfg(test)]
pub(crate) fn restore_wall_clock_for_test() {
    TEST_WALL_CLOCK_MILLIS.with(|cell| cell.set(None));
}

#[cfg(test)]
pub(crate) struct WallClockGuard;

#[cfg(test)]
impl Drop for WallClockGuard {
    fn drop(&mut self) {
        restore_wall_clock_for_test();
    }
}

#[cfg(test)]
pub(crate) fn install_wall_clock_millis_guard(millis: u64) -> WallClockGuard {
    install_wall_clock_millis_for_test(millis);
    WallClockGuard
}

#[inline]
pub(crate) fn monotonic_now() -> std::time::Instant {
    #[cfg(any(test, feature = "test-util"))]
    if let Some(now) = TEST_INSTANT.get() {
        return now;
    }
    std::time::Instant::now()
}

#[cfg(any(test, feature = "test-util"))]
thread_local! {
    static TEST_INSTANT: core::cell::Cell<Option<std::time::Instant>> =
        const { core::cell::Cell::new(None) };
}

/// Pin both clocks for one synchronous scheduler operation. Nested operations
/// restore the caller's clocks on every exit, including unwinding.
#[cfg(any(test, feature = "test-util"))]
pub fn with_test_time<R>(
    instant: std::time::Instant,
    wall_ms: Option<u64>,
    f: impl FnOnce() -> R,
) -> R {
    struct Restore {
        instant: Option<std::time::Instant>,
        wall: Option<Option<u64>>,
    }
    impl Drop for Restore {
        fn drop(&mut self) {
            TEST_INSTANT.set(self.instant);
            TEST_WALL_CLOCK_MILLIS.set(self.wall);
        }
    }
    let _restore = Restore {
        instant: TEST_INSTANT.replace(Some(instant)),
        wall: TEST_WALL_CLOCK_MILLIS.replace(Some(wall_ms)),
    };
    f()
}
