const CALLS: [&str; 1] = ["pause_step::matches_step"];

#[path = "crates/vb_runtime/src/recovery/full/boundary.rs"]
mod boundary {
impl RecoveredRunBoundary {
    fn pause(self) -> Option<Pause> {
        match self.inner {
            RecoveredRunBoundaryInner::OpenAsk(ask) => Some(Pause::OpenAsk(ask.step.get())),
            RecoveredRunBoundaryInner::OpenWaitEvent(wait) => {
                Some(Pause::OpenWaitEvent(wait.step().get()))
            }
            RecoveredRunBoundaryInner::WaitingTimer(timer) => {
                Some(Pause::WaitingTimer(timer.step.get()))
            }
            RecoveredRunBoundaryInner::TimedAsk(ask) => Some(Pause::TimedAsk(ask.step.get())),
            RecoveredRunBoundaryInner::None
            | RecoveredRunBoundaryInner::RetryTimer(_)
            | RecoveredRunBoundaryInner::PendingAction(_) => None,
        }
    }

    #[must_use]
    pub(crate) fn is_open_ask_step(self, step: StepIdx) -> bool {
        pause_step::matches_step(self.pause(), Pause::OpenAsk(step.get()))
    }

    #[must_use]
    pub(crate) fn is_open_wait_event_step(self, step: StepIdx) -> bool {
        pause_step::matches_step(self.pause(), Pause::OpenWaitEvent(step.get()))
    }

    #[must_use]
    pub(crate) fn is_waiting_timer_step(self, step: StepIdx) -> bool {
        pause_step::matches_step(self.pause(), Pause::WaitingTimer(step.get()))
    }

    #[must_use]
    pub(crate) fn is_timed_ask_step(self, step: StepIdx) -> bool {
        pause_step::matches_step(self.pause(), Pause::TimedAsk(step.get()))
    }
}
}
