use super::*;
use crate::recovery::image::ImageRefusal;
use crate::primitives::collect::CollectStatesCheckpointV1;
use crate::recovery::readers::{
    ActionAttempts, BoundGateRows, CollectRows, GateRows, HighestToken, IssuedActions,
    JournalBytes, NewestStart, RunEnding, RunTenant,
};
use crate::recovery::{ChargeRows, PendingTickets, RecoveredPendingActionTicket, SuspensionRows};
use serde::{Deserialize, Serialize};
use vb_storage::recovery::{PendingActionRows, ReplayedRowCounts};

/// The readers of a run as an image holds them. None of them had refused a row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct StoredRunRows {
    tenant: RunTenant,
    bytes: JournalBytes,
    token: HighestToken,
    issued: IssuedActions,
    action_attempts: ActionAttempts,
    collect: CollectStatesCheckpointV1,
    gates: Vec<crate::shard::types::OpenGate>,
    bound_gates: crate::manual_gate::StoredBoundLedger,
    run_attempts: attempts::OwnedAttemptRows,
    immediate: immediate_retry::ImmediateRetryRows,
    retried: retried_run::StoredAttempts,
    timer: retry_recovery::StoredRetryTimer,
    tickets: Vec<RecoveredPendingActionTicket>,
    suspended: SuspensionRows,
    charge: ChargeRows,
    timer_charge: ChargeRows,
    counts: ReplayedRowCounts,
    pending_actions: PendingActionRows,
    ending: RunEnding,
    newest_start: NewestStart,
}

impl StoredRunRows {
    pub(super) fn counts(&self) -> ReplayedRowCounts {
        self.counts
    }
}

impl RunRows {
    /// Nothing when a reader refused a row or waits for the next one.
    pub(super) fn stored(&self) -> Option<StoredRunRows> {
        self.abi.verdict().ok()?;
        Some(StoredRunRows {
            tenant: self.tenant,
            bytes: self.bytes,
            token: self.token,
            issued: self.issued,
            action_attempts: self.action_attempts.clone(),
            collect: self.collect.stored()?,
            gates: self.gates.stored()?,
            bound_gates: self.bound_gates.stored()?,
            run_attempts: self.run_attempts,
            immediate: self.immediate.clone(),
            retried: self.retried.stored()?,
            timer: self.timer.stored()?,
            tickets: self.tickets.stored()?,
            suspended: self.suspended.clone(),
            charge: self.charge.clone(),
            timer_charge: self.timer_charge.clone(),
            counts: self.counts,
            pending_actions: self.pending_actions.clone(),
            ending: self.ending,
            newest_start: self.newest_start,
        })
    }

    pub(super) fn from_stored(stored: StoredRunRows) -> Result<Self, ImageRefusal> {
        Ok(Self {
            abi: crate::recovery::ActionAbiRows::default(),
            tenant: stored.tenant,
            bytes: stored.bytes,
            token: stored.token,
            issued: stored.issued,
            action_attempts: stored.action_attempts,
            collect: CollectRows::from_stored(stored.collect)
                .ok_or(ImageRefusal::Body { part: "collect" })?,
            gates: GateRows::from_stored(stored.gates),
            bound_gates: BoundGateRows::from_stored(stored.bound_gates),
            run_attempts: stored.run_attempts,
            immediate: stored.immediate,
            retried: retried_run::RetriedRows::from_stored(stored.retried),
            timer: retry_recovery::RetryTimerRows::from_stored(stored.timer)?,
            tickets: PendingTickets::from_stored(stored.tickets),
            suspended: stored.suspended,
            charge: stored.charge,
            timer_charge: stored.timer_charge,
            counts: stored.counts,
            pending_actions: stored.pending_actions,
            ending: stored.ending,
            newest_start: stored.newest_start,
        })
    }
}
