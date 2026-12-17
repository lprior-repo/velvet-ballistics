#![forbid(unsafe_code)]

use vb_core::action::ActionTicket;
use vb_core::frame::RunFrame;
use vb_core::{CompiledNodeKind, CompiledWorkflow};
use vb_storage::JournalEvent;
use vb_storage::retry_timer::RetryTimerV1;

use super::completed_continuation::completed_tail_step;
use super::{RecoveredRunBoundary, RecoveredRunBoundaryKind};
use crate::{RuntimeError, RuntimeResult};

/// Frame counters that summary recovery cannot read from step states.
///
/// A frame hydrated from the summary seed starts with zero executed steps and
/// an unlimited parallel limit. Left alone, the step budget restarts after a
/// crash and the next action reuses sequence number zero, so a retry scheduled
/// after recovery carries a ticket that a later recovery rejects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RecoveredFrameCounters {
    executed: u64,
    max_parallel_in_flight: u16,
}

impl RecoveredFrameCounters {
    /// Counters for a frame the summary path will hydrate.
    ///
    /// The parallel limit is a function of the plan. The executed count is the
    /// greatest value the journal proves. `Do` mints a first-attempt ticket
    /// with `seq` equal to the executed count and charges one step when the
    /// completion is applied, and the count never decreases. The result is
    /// exact when the journal ends at such a ticket or its completion. Steps
    /// charged after the last ticket leave no durable count, so there it is a
    /// lower bound. In a serial plan an ask or timed wait at the boundary adds
    /// its suspension charge, which remains charged after it resolves.
    pub(crate) fn from_journal(
        boundary: RecoveredRunBoundary,
        events: &[JournalEvent],
        workflow: &CompiledWorkflow,
    ) -> RuntimeResult<Self> {
        let max_parallel_in_flight = crate::engine::drive::actions::compute_max_parallel_in_flight(
            workflow,
        )
        .map_err(|error| RuntimeError::Recovery {
            error: format!("recovered parallel limit: {error}"),
        })?;
        Ok(Self {
            executed: proven_executed(events).saturating_add(suspension_charge(
                boundary,
                events,
                workflow,
                max_parallel_in_flight,
            )),
            max_parallel_in_flight,
        })
    }

    /// Apply the counters to a frame hydrated from the summary seed.
    pub(crate) fn apply(self, frame: &mut RunFrame) -> RuntimeResult<()> {
        frame.set_max_parallel_in_flight(self.max_parallel_in_flight);
        while frame.executed() < self.executed {
            frame
                .increment_executed()
                .map_err(|_| RuntimeError::InvalidRecoveryHydration)?;
        }
        Ok(())
    }
}

/// Asks and waits charge one step at suspension. With parallel branches
/// a ticket minted in another branch may already include that charge.
fn suspension_charge(
    boundary: RecoveredRunBoundary,
    events: &[JournalEvent],
    workflow: &CompiledWorkflow,
    max_parallel_in_flight: u16,
) -> u64 {
    if max_parallel_in_flight != 0 {
        return 0;
    }
    let suspended = matches!(
        boundary.kind(),
        RecoveredRunBoundaryKind::OpenAsk
            | RecoveredRunBoundaryKind::TimedAsk
            | RecoveredRunBoundaryKind::WaitingTimer
    );
    u64::from(suspended || tail_resolved_suspension(events, workflow))
}

fn tail_resolved_suspension(events: &[JournalEvent], workflow: &CompiledWorkflow) -> bool {
    completed_tail_step(events, workflow)
        .and_then(|step| workflow.node(step))
        .is_some_and(|node| {
            matches!(
                node.kind,
                CompiledNodeKind::Ask { .. }
                    | CompiledNodeKind::WaitUntil { .. }
                    | CompiledNodeKind::WaitEvent { .. }
            )
        })
}

/// A restarted run begins a new frame, so tickets of an earlier run attempt
/// prove nothing about the current count.
fn proven_executed(events: &[JournalEvent]) -> u64 {
    let restarted = events
        .iter()
        .any(|event| matches!(event, JournalEvent::StepStarted { attempt, .. } if *attempt > 1));
    if restarted {
        return 0;
    }
    let mut retry = None;
    events
        .iter()
        .filter_map(|event| {
            if let JournalEvent::RetryTimerScheduled { timer, .. } = event {
                retry = Some(timer);
            }
            ticket_evidence(event, retry)
        })
        .max()
        .unwrap_or(0)
}

fn ticket_evidence(event: &JournalEvent, retry: Option<&RetryTimerV1>) -> Option<u64> {
    match event {
        JournalEvent::ActionScheduledTicket { ticket, .. } => executed_at_dispatch(*ticket),
        JournalEvent::ActionCompletedEnvelope { ticket, .. } => executed_at_dispatch(*ticket)
            .or_else(|| executed_at_retry(*ticket, retry))?
            .checked_add(1),
        _ => None,
    }
}

// A verified delayed retry reuses the original dispatch sequence.
fn executed_at_retry(ticket: ActionTicket, retry: Option<&RetryTimerV1>) -> Option<u64> {
    let timer = retry?;
    let failed = timer.failed_ticket;
    (ticket.run_attempt == 1
        && failed.run_attempt == ticket.run_attempt
        && ticket.step == failed.step
        && ticket.action == failed.action
        && ticket.seq == failed.seq
        && ticket.attempt == timer.next_attempt)
        .then(|| failed.seq.get())
}

/// Without a durable timer, a retry may carry `seq + 1` without charging a step.
fn executed_at_dispatch(ticket: ActionTicket) -> Option<u64> {
    (ticket.attempt == 1 && ticket.run_attempt == 1).then(|| ticket.seq.get())
}
