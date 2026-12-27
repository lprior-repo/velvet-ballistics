const CALLS: [&str; 3] = ["boundary_kernel::ask_is_open", "boundary_kernel::ask_timer_fits", "boundary_kernel::timer_may_fire"];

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
pub fn validate_timer_fire(
    state: &crate::shard::types::RunState,
    timer: PendingTimer,
) -> RuntimeResult<()> {
    let node = state
        .workflow
        .node(timer.step)
        .ok_or(RuntimeError::InvalidTimerFire)?;
    let step = match &node.kind {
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
    };
    boundary_kernel::timer_may_fire(
        timer_use(timer.kind),
        step,
        timer.step.get(),
        state.frame.pc().get(),
        pause_at(state, timer.step),
    )
    .then_some(())
    .ok_or(RuntimeError::InvalidTimerFire)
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
