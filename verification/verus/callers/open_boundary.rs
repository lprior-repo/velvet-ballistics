const CALLS: [&str; 6] = ["boundary_kernel::ask_is_open", "boundary_kernel::ask_timer_fits", "boundary_kernel::timer_may_fire", "boundary_kernel::timer_ends_run", "boundary_kernel::resolves_retry", "boundary_kernel::needs_timer"];

#[path = "crates/vb_runtime/src/shard/ask_authority.rs"]
mod ask_authority {
impl Shard {
    fn is_asking_boundary_current(
        state: &RunState,
        authority: PendingAskAuthority,
        ask_step: StepIdx,
    ) -> bool {
        boundary_kernel::ask_is_open(
            authority.step.get(),
            state.frame.pc().get(),
            ask_step.get(),
            pause_at(state, ask_step),
        )
    }

    fn ask_timer_matches(
        &self,
        run: RunId,
        ask_step: StepIdx,
        timeout: Option<vb_core::ids::SlotIdx>,
    ) -> bool {
        let armed = self
            .pending_timer_get(run)
            .map(|timer| (timer.step.get(), timer_use(timer.kind)));
        boundary_kernel::ask_timer_fits(timeout.is_some(), armed, ask_step.get())
    }
}
}

#[path = "crates/vb_runtime/src/shard/helpers/timer.rs"]
mod timer {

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
}

#[path = "crates/vb_runtime/src/shard/lifecycle/retry_delay.rs"]
mod retry_delay {
impl Shard {
    fn resolving_retry_timer(&self, run: RunId, state: &RunState) -> bool {
        use crate::shard::helpers::timer::{timed_step, timer_use};
        let step = state.frame.pc();
        let armed = self
            .pending_timer_get(run)
            .map(|timer| (timer.step.get(), timer_use(timer.kind)));
        state.workflow.node(step).is_some_and(|node| {
            crate::shard::boundary_kernel::resolves_retry(armed, step.get(), timed_step(node))
        })
    }
}
}
