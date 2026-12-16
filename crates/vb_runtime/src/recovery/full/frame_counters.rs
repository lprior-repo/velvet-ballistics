#![forbid(unsafe_code)]

use vb_core::CompiledWorkflow;
use vb_core::action::ActionTicket;
use vb_core::frame::RunFrame;
use vb_storage::JournalEvent;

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
    /// lower bound. A pending ask or timed wait charged its own step when it
    /// suspended; in a plan without parallel branches that charge follows every
    /// ticket, so it is added.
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
            executed: proven_executed(events)
                .saturating_add(suspension_charge(boundary, max_parallel_in_flight)),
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

/// `Ask` and `WaitUntil` charge one step at suspension. With parallel branches
/// a ticket minted in another branch may already include that charge.
fn suspension_charge(boundary: RecoveredRunBoundary, max_parallel_in_flight: u16) -> u64 {
    let suspended = matches!(
        boundary.kind(),
        RecoveredRunBoundaryKind::OpenAsk
            | RecoveredRunBoundaryKind::TimedAsk
            | RecoveredRunBoundaryKind::WaitingTimer
    );
    u64::from(suspended && max_parallel_in_flight == 0)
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
    events.iter().filter_map(ticket_evidence).max().unwrap_or(0)
}

fn ticket_evidence(event: &JournalEvent) -> Option<u64> {
    match event {
        JournalEvent::ActionScheduledTicket { ticket, .. } => executed_at_dispatch(*ticket),
        JournalEvent::ActionCompletedEnvelope { ticket, .. } => {
            executed_at_dispatch(*ticket)?.checked_add(1)
        }
        _ => None,
    }
}

/// A retried attempt may carry `seq + 1` without a charged step, so only a
/// first attempt is evidence.
fn executed_at_dispatch(ticket: ActionTicket) -> Option<u64> {
    (ticket.attempt == 1 && ticket.run_attempt == 1).then(|| ticket.seq.get())
}
