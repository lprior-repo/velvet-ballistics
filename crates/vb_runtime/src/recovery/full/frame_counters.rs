#![forbid(unsafe_code)]

use vb_core::{ActionTicket, CompiledNodeKind as K, CompiledWorkflow, RunFrame, StepIdx};
use vb_storage::JournalEvent as E;

use crate::{RuntimeError, RuntimeResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RecoveredFrameCounters {
    executed: u64,
    max_parallel_in_flight: u16,
}

impl RecoveredFrameCounters {
    pub(crate) fn from_journal(
        events: &[E],
        workflow: &CompiledWorkflow,
    ) -> RuntimeResult<Option<Self>> {
        Self::recover(events, workflow, AccountingScope::Summary)
    }

    pub(crate) fn from_retry_timer_journal(
        events: &[E],
        workflow: &CompiledWorkflow,
    ) -> RuntimeResult<Option<Self>> {
        Self::recover(events, workflow, AccountingScope::RetryTimerCheckpoint)
    }

    fn recover(
        events: &[E],
        workflow: &CompiledWorkflow,
        scope: AccountingScope,
    ) -> RuntimeResult<Option<Self>> {
        let Some(executed) = serial_executed(events, workflow, scope) else {
            return Ok(None);
        };
        let max_parallel_in_flight = crate::engine::drive::actions::compute_max_parallel_in_flight(
            workflow,
        )
        .map_err(|error| RuntimeError::Recovery {
            error: format!("recovered parallel limit: {error}"),
        })?;
        Ok(Some(Self {
            executed,
            max_parallel_in_flight,
        }))
    }

    pub(crate) fn matches_checkpoint(self, frame: &vb_core::frame::RunFrameCheckpointV1) -> bool {
        frame.executed == self.executed
            && frame.parallel_in_flight == 0
            && frame.max_parallel_in_flight == self.max_parallel_in_flight
    }

    pub(crate) fn apply(self, frame: &mut RunFrame) -> RuntimeResult<()> {
        frame.set_max_parallel_in_flight(self.max_parallel_in_flight);
        frame
            .charge_executed(self.executed)
            .map_err(|_| RuntimeError::InvalidRecoveryHydration)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Ready,
    Started(StepIdx),
    Action(ActionTicket),
    Asking(StepIdx),
    Answered(StepIdx),
    Waiting(StepIdx),
    OpenWaitStart(StepIdx),
    RoutedWaitFailure(StepIdx),
}

#[derive(Clone, Copy)]
enum AccountingScope {
    Summary,
    RetryTimerCheckpoint,
}

fn serial_executed(events: &[E], plan: &CompiledWorkflow, scope: AccountingScope) -> Option<u64> {
    let (
        E::RunAccepted {
            seq: vb_storage::EventSeq::ZERO,
            ..
        },
        tail,
    ) = events.split_first()?
    else {
        return None;
    };
    let mut ledger = Ledger {
        state: Phase::Ready,
        executed: 0,
        epoch: 1,
        failed: false,
        scope,
    };
    for event in tail {
        ledger.observe(event, plan)?;
    }
    ledger.at_cut(events, plan)
}

struct Ledger {
    state: Phase,
    executed: u64,
    epoch: u16,
    failed: bool,
    scope: AccountingScope,
}

impl Ledger {
    fn observe(&mut self, event: &E, plan: &CompiledWorkflow) -> Option<()> {
        if let E::RetryCheckpoint { attempt, .. } = event {
            if !self.failed || self.epoch.checked_add(1) != Some(*attempt) {
                return None;
            }
            self.epoch = *attempt;
            self.failed = false;
            return Some(());
        }
        if self.failed
            || (event.attempt().is_some_and(|attempt| attempt != self.epoch)
                && !attempt_is_not_the_run_attempt(event))
        {
            return None;
        }
        if let E::AskTimedOutEvent { step, .. } = event {
            return self.ask_timed_out(*step);
        }
        if matches!(event, E::RunFailedEvent { .. }) && self.state == Phase::Ready {
            self.failed = true;
        } else {
            let (state, charge) = self
                .state
                .transition(event, plan, self.executed, self.scope)?;
            self.executed = self.executed.checked_add(u64::from(charge))?;
            self.state = state;
        }
        Some(())
    }

    /// A timed-out ask is not charged, like a failed action: a retry asks again.
    fn ask_timed_out(&mut self, step: StepIdx) -> Option<()> {
        if self.state != Phase::Asking(step) {
            return None;
        }
        self.executed = self.executed.checked_sub(1)?;
        self.state = Phase::Ready;
        Some(())
    }

    fn at_cut(&self, events: &[E], plan: &CompiledWorkflow) -> Option<u64> {
        let executed = self.executed;
        match self.state {
            Phase::OpenWaitStart(_) => executed.checked_add(1),
            Phase::Started(step) if !is_routed_handler_start(events, plan, step) => None,
            Phase::Answered(_) | Phase::RoutedWaitFailure(_) => None,
            _ => Some(executed),
        }
    }
}

/// Action failures carry the action attempt, and the runtime writes wait and
/// ask events with attempt 1 in every run attempt. The StepStarted before them
/// carries the run attempt.
fn attempt_is_not_the_run_attempt(event: &E) -> bool {
    matches!(
        event,
        E::ActionFailedEvent { .. }
            | E::WaitScheduledEvent { .. }
            | E::WaitResolvedEvent { .. }
            | E::AskScheduledEvent { .. }
            | E::AskAnsweredEvent { .. }
            | E::AskTimedOutEvent { .. }
    )
}

fn is_routed_handler_start(events: &[E], plan: &CompiledWorkflow, started: StepIdx) -> bool {
    let [
        ..,
        E::ActionFailedEvent { step: failed, .. },
        E::StepStarted { step, .. },
    ] = events
    else {
        return false;
    };
    *step == started
        && super::handler_route_for_failure(plan, *failed)
            .is_some_and(|route| route.handler == started)
}

impl Phase {
    fn transition(
        self,
        event: &E,
        plan: &CompiledWorkflow,
        executed: u64,
        scope: AccountingScope,
    ) -> Option<(Self, bool)> {
        match event {
            E::StepStarted { step, .. }
                if self == Self::Ready || self == Self::RoutedWaitFailure(*step) =>
            {
                Self::start(*step, plan, scope)
            }
            E::StepSucceeded { step, .. } => self.success(*step, plan, scope),
            E::ActionScheduledTicket { .. }
            | E::ActionCompletedEnvelope { .. }
            | E::ActionFailedEvent { .. } => self.action(event, plan, executed, scope),
            E::RetryTimerScheduled { .. } if self == Self::Ready => Some((self, false)),
            event if accounting_neutral(event) => Some((self, false)),
            _ => self.suspension(event, plan),
        }
    }

    fn action(
        self,
        event: &E,
        plan: &CompiledWorkflow,
        executed: u64,
        scope: AccountingScope,
    ) -> Option<(Self, bool)> {
        match event {
            E::ActionScheduledTicket { ticket, .. }
                if self == Self::Started(ticket.step)
                    && matches!(plan.node(ticket.step)?.kind, K::Do { action, .. } if action == ticket.action)
                    && scope.matches_dispatch_charge(*ticket, executed) =>
            {
                Some((Self::Action(*ticket), false))
            }
            E::ActionCompletedEnvelope { ticket, .. } if self == Self::Action(*ticket) => {
                Some((Self::Ready, true))
            }
            E::ActionFailedEvent {
                step,
                action,
                attempt,
                ..
            } if matches!(self, Self::Action(t) if (t.step, t.action, t.attempt) == (*step, *action, *attempt)) => {
                Some((Self::Ready, false))
            }
            _ => None,
        }
    }

    fn suspension(self, event: &E, plan: &CompiledWorkflow) -> Option<(Self, bool)> {
        match event {
            E::AskScheduledEvent { step, .. }
                if self == Self::Started(*step)
                    && matches!(plan.node(*step)?.kind, K::Ask { .. }) =>
            {
                Some((Self::Asking(*step), true))
            }
            E::AskAnsweredEvent { step, .. } if self == Self::Asking(*step) => {
                Some((Self::Answered(*step), false))
            }
            E::WaitScheduledEvent { step, .. }
                if self == Self::Started(*step)
                    && matches!(
                        plan.node(*step)?.kind,
                        K::WaitUntil { .. } | K::WaitEvent { .. }
                    ) =>
            {
                Some((Self::Waiting(*step), true))
            }
            _ => self.wait_outcome(event, plan),
        }
    }

    fn wait_outcome(self, event: &E, plan: &CompiledWorkflow) -> Option<(Self, bool)> {
        match event {
            E::StepFailed { step, .. }
                if matches!(self, Self::Started(active) | Self::OpenWaitStart(active) if active == *step)
                    && matches!(
                        plan.node(*step)?.kind,
                        K::WaitEvent { .. } | K::WaitUntil { .. }
                    ) =>
            {
                Some((
                    Self::RoutedWaitFailure(plan.node(*step)?.routing.error.handler()?),
                    true,
                ))
            }
            E::WaitResolvedEvent { step, .. } if self == Self::OpenWaitStart(*step) => {
                Some((Self::Ready, true))
            }
            E::WaitResolvedEvent { step, .. } if self == Self::Waiting(*step) => {
                Some((Self::Ready, false))
            }
            E::WaitResolvedEvent { step, .. }
                if self == Self::Started(*step)
                    && matches!(plan.node(*step)?.kind, K::Do { .. }) =>
            {
                Some((self, false))
            }
            _ => None,
        }
    }

    fn start(
        step: StepIdx,
        plan: &CompiledWorkflow,
        scope: AccountingScope,
    ) -> Option<(Self, bool)> {
        match &plan.node(step)?.kind {
            K::WaitEvent { timeout_slot, .. } if timeout_slot.slot().is_none() => {
                Some((Self::OpenWaitStart(step), false))
            }
            K::Do { .. } | K::WaitUntil { .. } | K::Ask { .. } | K::WaitEvent { .. } => {
                Some((Self::Started(step), false))
            }
            kind if scope.unit_success(kind) => Some((Self::Started(step), false)),
            _ => None,
        }
    }

    fn success(
        self,
        step: StepIdx,
        plan: &CompiledWorkflow,
        scope: AccountingScope,
    ) -> Option<(Self, bool)> {
        match self {
            Self::Answered(active) if active == step => Some((Self::Ready, false)),
            Self::Action(ticket) if ticket.step == step => Some((Self::Ready, true)),
            Self::Started(active)
                if active == step && scope.unit_success(&plan.node(step)?.kind) =>
            {
                Some((Self::Ready, true))
            }
            _ => None,
        }
    }
}

impl AccountingScope {
    fn matches_dispatch_charge(self, ticket: ActionTicket, executed: u64) -> bool {
        ticket.seq.get() == executed || (matches!(self, Self::Summary) && ticket.attempt != 1)
    }

    fn unit_success(self, kind: &K) -> bool {
        match kind {
            K::Nop
            | K::SetConst { .. }
            | K::Copy { .. }
            | K::EvalExpr { .. }
            | K::BuildList { .. }
            | K::BuildObject { .. }
            | K::Choose { .. }
            | K::ChooseSlot { .. }
            | K::Jump { .. }
            | K::Finish { .. }
            | K::AskResume { .. }
            | K::ErrorHandler { .. }
            | K::RetryCheck { .. } => true,
            K::RepeatStart { .. } | K::RepeatCheck { .. } | K::RepeatFinish { .. } => {
                matches!(self, Self::RetryTimerCheckpoint)
            }
            _ => false,
        }
    }
}

fn accounting_neutral(event: &E) -> bool {
    matches!(
        event,
        E::RunAdmission { .. }
            | E::RunAdmissionBudget { .. }
            | E::RunBudgetOriginEvent { .. }
            | E::TenantAdmissionEvent { .. }
            | E::CompatibilityDecisionEvent { .. }
            | E::PolicyDecisionEvent { .. }
            | E::GateOpenedEvent { .. }
            | E::GateOpenedBoundEvent { .. }
            | E::GateDecisionEvent { .. }
            | E::GateDecisionBoundEvent { .. }
            | E::RunResumed { .. }
            | E::SlotWrittenEvent { .. }
    )
}
