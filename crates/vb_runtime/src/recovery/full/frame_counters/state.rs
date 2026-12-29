//! Persisted accounting state, initial values and reconstruction from a journal.
use super::{At, E, LastMoves, Stage};
use crate::{RuntimeError, RuntimeResult};
use serde::{Deserialize, Serialize};
use vb_core::{ActionTicket, CompiledWorkflow, StepIdx};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RecoveredFrameCounters {
    pub(super) executed: u64,
    pub(super) parallel_in_flight: u16,
    pub(super) max_parallel_in_flight: u16,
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
    pub(super) ledger: Option<Ledger>,
    pub(super) accepted: bool,
    pub(super) last_moves: LastMoves,
}

impl ChargeRows {
    pub(crate) const fn new(scope: AccountingScope) -> Self {
        Self {
            ledger: Some(Ledger::new(scope)),
            accepted: false,
            last_moves: LastMoves::Other,
        }
    }

    #[cfg(test)]
    pub(crate) fn started_handler(&self, plan: &CompiledWorkflow) -> bool {
        matches!(self.last_moves, LastMoves::StartedBehind(_, step)
            if super::is_routed_handler_start(self.last_moves, plan, step))
    }
}

/// A Together block that has started and not joined.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct OpenGroup {
    pub(super) start: StepIdx,
    pub(super) join: StepIdx,
    pub(super) branches: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Ledger {
    pub(super) at: At,
    pub(super) ticket: Option<ActionTicket>,
    pub(super) executed: u64,
    pub(super) epoch: u16,
    pub(super) failed: bool,
    pub(super) scope: AccountingScope,
    pub(super) parallel: u16,
    pub(super) groups: Vec<OpenGroup>,
    pub(super) failed_action: Option<StepIdx>,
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
}

/// Action failures carry the action attempt, and the runtime writes wait and
/// ask events with attempt 1 in every run attempt. The StepStarted before them
/// carries the run attempt.
pub(super) fn attempt_is_not_the_run_attempt(event: &E) -> bool {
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
