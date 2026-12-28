#![forbid(unsafe_code)]

use vb_core::ids::StepIdx;

use super::RecoveredPendingActionTicket;
use super::event_wait::RecoveredOpenWaitEvent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RecoveredRetryTimer {
    pub(crate) step: StepIdx,
    pub(crate) generation: u64,
    pub(crate) deadline_unix_ms: u64,
    pub(crate) delay_ms: u64,
    /// Fencing token of the failed attempt. The next attempt must mint a
    /// larger one, so recovery restores the counter from it.
    pub(crate) failed_fencing_token: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RecoveredRunBoundaryKind {
    None,
    PendingAction,
    OpenAsk,
    OpenWaitEvent,
    RetryTimer,
    WaitingTimer,
    TimedAsk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecoveredRunBoundaryInner {
    None,
    PendingAction(RecoveredPendingActionTicket),
    OpenAsk(RecoveredOpenAsk),
    OpenWaitEvent(RecoveredOpenWaitEvent),
    RetryTimer(RecoveredRetryTimer),
    WaitingTimer(RecoveredTimerSuspension),
    TimedAsk(RecoveredTimerSuspension),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecoveredRunBoundary {
    inner: RecoveredRunBoundaryInner,
}

impl RecoveredRunBoundary {
    #[must_use]
    pub(crate) const fn none() -> Self {
        Self {
            inner: RecoveredRunBoundaryInner::None,
        }
    }

    #[must_use]
    pub(crate) const fn from_pending_action(ticket: RecoveredPendingActionTicket) -> Self {
        Self {
            inner: RecoveredRunBoundaryInner::PendingAction(ticket),
        }
    }

    #[must_use]
    pub(crate) const fn from_open_ask(ask: RecoveredOpenAsk) -> Self {
        Self {
            inner: RecoveredRunBoundaryInner::OpenAsk(ask),
        }
    }

    #[must_use]
    pub(crate) const fn from_open_wait_event(wait: RecoveredOpenWaitEvent) -> Self {
        Self {
            inner: RecoveredRunBoundaryInner::OpenWaitEvent(wait),
        }
    }

    #[must_use]
    pub(crate) const fn from_retry_timer(timer: RecoveredRetryTimer) -> Self {
        Self {
            inner: RecoveredRunBoundaryInner::RetryTimer(timer),
        }
    }

    #[must_use]
    pub(crate) const fn retry_timer(self) -> Option<RecoveredRetryTimer> {
        match self.inner {
            RecoveredRunBoundaryInner::RetryTimer(timer) => Some(timer),
            _ => None,
        }
    }

    #[must_use]
    pub(crate) const fn from_waiting_timer(timer: RecoveredTimerSuspension) -> Self {
        Self {
            inner: RecoveredRunBoundaryInner::WaitingTimer(timer),
        }
    }

    #[must_use]
    pub(crate) const fn from_timed_ask(ask: RecoveredTimerSuspension) -> Self {
        Self {
            inner: RecoveredRunBoundaryInner::TimedAsk(ask),
        }
    }

    #[must_use]
    pub const fn kind(self) -> RecoveredRunBoundaryKind {
        match self.inner {
            RecoveredRunBoundaryInner::RetryTimer(_) => RecoveredRunBoundaryKind::RetryTimer,
            RecoveredRunBoundaryInner::None => RecoveredRunBoundaryKind::None,
            RecoveredRunBoundaryInner::PendingAction(_) => RecoveredRunBoundaryKind::PendingAction,
            RecoveredRunBoundaryInner::OpenAsk(_) => RecoveredRunBoundaryKind::OpenAsk,
            RecoveredRunBoundaryInner::OpenWaitEvent(_) => RecoveredRunBoundaryKind::OpenWaitEvent,
            RecoveredRunBoundaryInner::WaitingTimer(_) => RecoveredRunBoundaryKind::WaitingTimer,
            RecoveredRunBoundaryInner::TimedAsk(_) => RecoveredRunBoundaryKind::TimedAsk,
        }
    }

    #[must_use]
    pub(crate) const fn pending_action_ticket(self) -> Option<RecoveredPendingActionTicket> {
        match self.inner {
            RecoveredRunBoundaryInner::PendingAction(ticket) => Some(ticket),
            RecoveredRunBoundaryInner::None
            | RecoveredRunBoundaryInner::RetryTimer(_)
            | RecoveredRunBoundaryInner::OpenAsk(_)
            | RecoveredRunBoundaryInner::OpenWaitEvent(_)
            | RecoveredRunBoundaryInner::WaitingTimer(_)
            | RecoveredRunBoundaryInner::TimedAsk(_) => None,
        }
    }

    #[must_use]
    pub const fn open_ask(self) -> Option<RecoveredOpenAsk> {
        match self.inner {
            RecoveredRunBoundaryInner::OpenAsk(ask) => Some(ask),
            RecoveredRunBoundaryInner::None
            | RecoveredRunBoundaryInner::RetryTimer(_)
            | RecoveredRunBoundaryInner::PendingAction(_)
            | RecoveredRunBoundaryInner::OpenWaitEvent(_)
            | RecoveredRunBoundaryInner::WaitingTimer(_)
            | RecoveredRunBoundaryInner::TimedAsk(_) => None,
        }
    }

    #[must_use]
    pub(crate) const fn open_wait_event(self) -> Option<RecoveredOpenWaitEvent> {
        match self.inner {
            RecoveredRunBoundaryInner::OpenWaitEvent(wait) => Some(wait),
            RecoveredRunBoundaryInner::None
            | RecoveredRunBoundaryInner::RetryTimer(_)
            | RecoveredRunBoundaryInner::PendingAction(_)
            | RecoveredRunBoundaryInner::OpenAsk(_)
            | RecoveredRunBoundaryInner::WaitingTimer(_)
            | RecoveredRunBoundaryInner::TimedAsk(_) => None,
        }
    }

    #[must_use]
    pub const fn waiting_timer(self) -> Option<RecoveredTimerSuspension> {
        match self.inner {
            RecoveredRunBoundaryInner::WaitingTimer(timer) => Some(timer),
            RecoveredRunBoundaryInner::None
            | RecoveredRunBoundaryInner::RetryTimer(_)
            | RecoveredRunBoundaryInner::PendingAction(_)
            | RecoveredRunBoundaryInner::OpenAsk(_)
            | RecoveredRunBoundaryInner::OpenWaitEvent(_)
            | RecoveredRunBoundaryInner::TimedAsk(_) => None,
        }
    }

    #[must_use]
    pub const fn timed_ask(self) -> Option<RecoveredTimerSuspension> {
        match self.inner {
            RecoveredRunBoundaryInner::TimedAsk(ask) => Some(ask),
            RecoveredRunBoundaryInner::None
            | RecoveredRunBoundaryInner::RetryTimer(_)
            | RecoveredRunBoundaryInner::PendingAction(_)
            | RecoveredRunBoundaryInner::OpenAsk(_)
            | RecoveredRunBoundaryInner::OpenWaitEvent(_)
            | RecoveredRunBoundaryInner::WaitingTimer(_) => None,
        }
    }

    #[must_use]
    pub(crate) fn is_open_ask_step(self, step: StepIdx) -> bool {
        match self.inner {
            RecoveredRunBoundaryInner::OpenAsk(ask) => ask.step == step,
            RecoveredRunBoundaryInner::None
            | RecoveredRunBoundaryInner::RetryTimer(_)
            | RecoveredRunBoundaryInner::PendingAction(_)
            | RecoveredRunBoundaryInner::OpenWaitEvent(_)
            | RecoveredRunBoundaryInner::WaitingTimer(_)
            | RecoveredRunBoundaryInner::TimedAsk(_) => false,
        }
    }

    #[must_use]
    pub(crate) fn is_open_wait_event_step(self, step: StepIdx) -> bool {
        matches!(self.inner, RecoveredRunBoundaryInner::OpenWaitEvent(wait) if wait.step() == step)
    }

    #[must_use]
    pub(crate) fn is_waiting_timer_step(self, step: StepIdx) -> bool {
        match self.inner {
            RecoveredRunBoundaryInner::WaitingTimer(timer) => timer.step == step,
            RecoveredRunBoundaryInner::None
            | RecoveredRunBoundaryInner::RetryTimer(_)
            | RecoveredRunBoundaryInner::PendingAction(_)
            | RecoveredRunBoundaryInner::OpenAsk(_)
            | RecoveredRunBoundaryInner::OpenWaitEvent(_)
            | RecoveredRunBoundaryInner::TimedAsk(_) => false,
        }
    }

    #[must_use]
    pub(crate) fn is_timed_ask_step(self, step: StepIdx) -> bool {
        match self.inner {
            RecoveredRunBoundaryInner::TimedAsk(ask) => ask.step == step,
            RecoveredRunBoundaryInner::None
            | RecoveredRunBoundaryInner::RetryTimer(_)
            | RecoveredRunBoundaryInner::PendingAction(_)
            | RecoveredRunBoundaryInner::OpenAsk(_)
            | RecoveredRunBoundaryInner::OpenWaitEvent(_)
            | RecoveredRunBoundaryInner::WaitingTimer(_) => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecoveredOpenAsk {
    step: StepIdx,
    boundary_seq: vb_storage::EventSeq,
}

impl RecoveredOpenAsk {
    #[must_use]
    pub(crate) const fn new(step: StepIdx, boundary_seq: vb_storage::EventSeq) -> Self {
        Self { step, boundary_seq }
    }

    #[must_use]
    pub const fn step(self) -> StepIdx {
        self.step
    }

    #[must_use]
    pub(crate) const fn boundary_seq(self) -> vb_storage::EventSeq {
        self.boundary_seq
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecoveredTimerSuspension {
    step: StepIdx,
    boundary_seq: vb_storage::EventSeq,
    deadline_unix_ms: Option<u64>,
}

impl RecoveredTimerSuspension {
    #[must_use]
    pub(crate) const fn new(
        step: StepIdx,
        boundary_seq: vb_storage::EventSeq,
        deadline_unix_ms: Option<u64>,
    ) -> Self {
        Self {
            step,
            boundary_seq,
            deadline_unix_ms,
        }
    }

    /// `None` for a schedule journaled without its deadline.
    #[must_use]
    pub(crate) const fn deadline_unix_ms(self) -> Option<u64> {
        self.deadline_unix_ms
    }

    #[must_use]
    pub const fn step(self) -> StepIdx {
        self.step
    }

    #[must_use]
    pub(crate) const fn boundary_seq(self) -> vb_storage::EventSeq {
        self.boundary_seq
    }
}
