#![forbid(unsafe_code)]

use vb_core::{ActionTicket, CompiledNodeKind as K, CompiledWorkflow, RunFrame, StepIdx};
use vb_storage::JournalEvent as E;
use vb_storage::recovery::complete_scalar::keeps_position;

use crate::{RuntimeError, RuntimeResult};
use serde::{Deserialize, Serialize};

#[path = "frame_counters/recovery_charge_match.rs"]
mod recovery_charge_match;
#[path = "parallel_ledger.rs"]
mod parallel_ledger;
use parallel_ledger::Lanes;
#[path = "handler_start_kernel.rs"]
mod handler_start_kernel;
use handler_start_kernel::{LastMoves, Move};
#[path = "step_charge.rs"]
mod step_charge;
use step_charge::{At, Kind, Row, Stage};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RecoveredFrameCounters {
    executed: u64,
    parallel_in_flight: u16,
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
        let mut rows = ChargeRows::new(scope);
        for event in events {
            rows.push(event, workflow);
        }
        Self::of(&rows, workflow)
    }

    pub(crate) fn of(
        rows: &ChargeRows,
        workflow: &CompiledWorkflow,
    ) -> RuntimeResult<Option<Self>> {
        let Some((executed, parallel_in_flight)) = rows.counters(workflow) else {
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
            parallel_in_flight,
            max_parallel_in_flight,
        }))
    }

    pub(crate) fn matches_checkpoint(self, frame: &vb_core::frame::RunFrameCheckpointV1) -> bool {
        recovery_charge_match::same_charge(
            self.executed,
            self.parallel_in_flight,
            self.max_parallel_in_flight,
            frame.executed,
            frame.parallel_in_flight,
            frame.max_parallel_in_flight,
        )
    }

    pub(crate) fn apply(self, frame: &mut RunFrame) -> RuntimeResult<()> {
        frame.set_max_parallel_in_flight(self.max_parallel_in_flight);
        frame
            .charge_executed(self.executed)
            .map_err(|_| RuntimeError::InvalidRecoveryHydration)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum AccountingScope {
    Summary,
    RetryTimerCheckpoint,
}

/// The steps charged and the branches in flight that the rows of a run account for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ChargeRows {
    /// `None` behind a row that no engine can have written there.
    ledger: Option<Ledger>,
    accepted: bool,
    last_moves: LastMoves,
}

impl ChargeRows {
    pub(crate) const fn new(scope: AccountingScope) -> Self {
        Self {
            ledger: Some(Ledger::new(scope)),
            accepted: false,
            last_moves: LastMoves::Other,
        }
    }

    pub(crate) fn push(&mut self, event: &E, plan: &CompiledWorkflow) {
        self.last_moves = handler_start_kernel::after(self.last_moves, last_move(event));
        let observed = if self.accepted {
            self.ledger
                .as_mut()
                .and_then(|ledger| ledger.observe(event, plan))
        } else {
            self.accepted = true;
            matches!(event, E::RunAccepted { seq, .. } if seq.get() == 0).then_some(())
        };
        if observed.is_none() {
            self.ledger = None;
        }
    }

    #[cfg(test)]
    pub(crate) fn started_handler(&self, plan: &CompiledWorkflow) -> bool {
        matches!(self.last_moves, LastMoves::StartedBehind(_, step)
            if is_routed_handler_start(self.last_moves, plan, step))
    }

    fn counters(&self, plan: &CompiledWorkflow) -> Option<(u64, u16)> {
        let ledger = self.ledger.as_ref().filter(|_| self.accepted)?;
        Some((ledger.at_cut(self.last_moves, plan)?, ledger.parallel))
    }
}

fn last_move(event: &E) -> Move {
    match event {
        event if keeps_position(event) => Move::None,
        E::ActionFailedEvent { step, .. } => Move::ActionFailed(step.get()),
        E::StepStarted { step, .. } => Move::Started(step.get()),
        _ => Move::Other,
    }
}

/// A Together block that has started and not joined.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct OpenGroup {
    start: StepIdx,
    join: StepIdx,
    branches: u16,
}

impl OpenGroup {
    /// Mirrors the engine: a failure inside the group leaves it when its handler
    /// lies outside.
    fn is_abandoned_by(&self, failed: StepIdx, handler: StepIdx) -> bool {
        recovery_charge_match::exits_group(
            self.start.get(),
            self.join.get(),
            failed.get(),
            handler.get(),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Ledger {
    at: At,
    ticket: Option<ActionTicket>,
    executed: u64,
    epoch: u16,
    failed: bool,
    scope: AccountingScope,
    parallel: u16,
    groups: Vec<OpenGroup>,
    failed_action: Option<StepIdx>,
}

impl Ledger {
    const fn new(scope: AccountingScope) -> Self {
        Self {
            at: At {
                stage: Stage::Ready,
                step: 0,
            },
            ticket: None,
            executed: 0,
            epoch: 1,
            failed: false,
            scope,
            parallel: 0,
            groups: Vec::new(),
            failed_action: None,
        }
    }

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
        if matches!(event, E::RunFailedEvent { .. }) && self.at.stage == Stage::Ready {
            self.failed = true;
            return Some(());
        }
        let (step, row) = self.read(event, plan)?;
        let (at, charge) = step_charge::after(self.at, step.get(), row)?;
        self.executed = step_charge::count(self.executed, charge)?;
        self.at = at;
        if let E::ActionScheduledTicket { ticket, .. } = event {
            self.ticket = Some(*ticket);
        }
        self.observe_lanes(event, plan)
    }

    /// The row as the kernel sees it, or nothing when it has no place in an
    /// accepted run.
    fn read(&self, event: &E, plan: &CompiledWorkflow) -> Option<(StepIdx, Row)> {
        let kind = |step| kind_of(step, plan, self.scope);
        Some(match event {
            E::StepStarted { step, .. } => (*step, Row::Started(kind(*step)?)),
            E::StepSucceeded { step, .. } => (*step, Row::Succeeded(kind(*step)?)),
            E::StepFailed { step, .. } => (*step, Row::Failed(failure_handler(*step, plan))),
            E::AskScheduledEvent { step, .. } => (*step, Row::Asked(kind(*step)?)),
            E::AskAnsweredEvent { step, .. } => (*step, Row::Answered),
            E::AskTimedOutEvent { step, .. } => (*step, Row::AskTimedOut),
            E::WaitScheduledEvent { step, .. } => (*step, Row::WaitScheduled(kind(*step)?)),
            E::WaitResolvedEvent { step, .. } => (*step, Row::WaitResolved(kind(*step)?)),
            E::RetryTimerScheduled { .. } => (StepIdx::ZERO, Row::RetryTimer),
            event if accounting_neutral(event) => (StepIdx::ZERO, Row::Neutral),
            _ => return self.read_action(event, plan),
        })
    }

    fn read_action(&self, event: &E, plan: &CompiledWorkflow) -> Option<(StepIdx, Row)> {
        Some(match event {
            E::ActionScheduledTicket { ticket, .. } => {
                let planned = matches!(plan.node(ticket.step)?.kind, K::Do { action, .. } if action == ticket.action);
                let fits = planned && self.scope.matches_dispatch_charge(*ticket, self.executed);
                (ticket.step, Row::Dispatched(fits))
            }
            E::ActionCompletedEnvelope { ticket, .. } => {
                (ticket.step, Row::Completed(self.ticket == Some(*ticket)))
            }
            E::ActionFailedEvent {
                step,
                action,
                attempt,
                ..
            } => {
                let dispatched = self.ticket.map(|t| (t.step, t.action, t.attempt));
                let same = dispatched == Some((*step, *action, *attempt));
                (*step, Row::ActionFailed(same))
            }
            _ => return None,
        })
    }

    fn observe_lanes(&mut self, event: &E, plan: &CompiledWorkflow) -> Option<()> {
        match event {
            E::StepSucceeded { step, .. } => self.observe_group(*step, plan)?,
            E::StepFailed { step, .. } if self.at.stage == Stage::Routed => {
                self.abandon_groups(*step, StepIdx::new(self.at.step))?;
            }
            E::StepStarted { step, .. } => {
                if let Some(failed) = self.failed_action.take()
                    && failed != *step
                {
                    self.abandon_groups(failed, *step)?;
                }
            }
            E::ActionFailedEvent { step, .. } => self.failed_action = Some(*step),
            _ => {}
        }
        Some(())
    }

    fn observe_group(&mut self, step: StepIdx, plan: &CompiledWorkflow) -> Option<()> {
        let lanes = match &plan.node(step)?.kind {
            K::TogetherStart { branches, join } => {
                let branches = u16::try_from(branches.len()).ok()?;
                self.groups.push(OpenGroup {
                    start: step,
                    join: *join,
                    branches,
                });
                Lanes::Open(branches)
            }
            K::TogetherJoin { .. } => {
                let group = self.groups.pop().filter(|group| group.join == step)?;
                Lanes::Close(group.branches)
            }
            _ => Lanes::Keep,
        };
        self.parallel = parallel_ledger::after(self.parallel, lanes)?;
        Some(())
    }

    fn abandon_groups(&mut self, failed: StepIdx, handler: StepIdx) -> Option<()> {
        for group in &self.groups {
            if group.is_abandoned_by(failed, handler) {
                self.parallel =
                    parallel_ledger::after(self.parallel, Lanes::Close(group.branches))?;
            }
        }
        self.groups
            .retain(|group| !group.is_abandoned_by(failed, handler));
        Some(())
    }

    fn at_cut(&self, last_moves: LastMoves, plan: &CompiledWorkflow) -> Option<u64> {
        let handler_next = matches!(self.at.stage, Stage::Started)
            && is_routed_handler_start(last_moves, plan, self.at.step);
        step_charge::at_cut(self.at.stage, self.executed, handler_next)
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
            | E::SuspensionDeadlineEvent { .. }
            | E::WaitResolvedEvent { .. }
            | E::AskScheduledEvent { .. }
            | E::AskAnsweredEvent { .. }
            | E::AskTimedOutEvent { .. }
    )
}

fn is_routed_handler_start(last_moves: LastMoves, plan: &CompiledWorkflow, started: u16) -> bool {
    matches!(last_moves, LastMoves::StartedBehind(failed, step) if step == started
        && super::handler_route_for_failure(plan, StepIdx::new(failed))
            .is_some_and(|route| route.handler.get() == started))
}

impl AccountingScope {
    fn matches_dispatch_charge(self, ticket: ActionTicket, executed: u64) -> bool {
        ticket.seq.get() == executed || (matches!(self, Self::Summary) && ticket.attempt != 1)
    }

    /// Steps that charge one unit when they succeed and never suspend. The
    /// summary cannot rebuild a loop, so there loops stay unproven.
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
            K::Do { .. } | K::Ask { .. } | K::WaitUntil { .. } | K::WaitEvent { .. } => false,
            _ => matches!(self, Self::RetryTimerCheckpoint),
        }
    }
}

/// What the plan says about a step.
fn kind_of(step: StepIdx, plan: &CompiledWorkflow, scope: AccountingScope) -> Option<Kind> {
    Some(match &plan.node(step)?.kind {
        K::WaitEvent { timeout_slot, .. } if timeout_slot.slot().is_none() => Kind::OpenWait,
        K::WaitUntil { .. } | K::WaitEvent { .. } => Kind::Wait,
        K::Do { .. } => Kind::Action,
        K::Ask { .. } => Kind::Ask,
        kind if scope.unit_success(kind) => Kind::Unit,
        _ => Kind::Unproven,
    })
}

/// The handler that continues the run when this step fails by itself.
fn failure_handler(step: StepIdx, plan: &CompiledWorkflow) -> Option<u16> {
    let node = plan.node(step)?;
    vb_core::engine::routes_step_failure(&node.kind).then_some(())?;
    node.routing.error.handler().map(StepIdx::get)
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
            | E::SuspensionDeadlineEvent { .. }
            | E::SlotWrittenEvent { .. }
    )
}

#[cfg(all(test, not(kani)))]
#[path = "frame_counters/tests.rs"]
mod tests;
