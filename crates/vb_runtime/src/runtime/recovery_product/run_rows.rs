use super::*;
use crate::recovery::readers::{
    ActionAttempts, BoundGateRows, CollectRows, GateRows, HighestToken, IssuedActions,
    JournalBytes, NewestStart, RowReader, RunEnding, RunTenant,
};
use crate::recovery::{AccountingScope, ActionAbiRows, ChargeRows, PendingTickets, SuspensionRows};
use vb_storage::JournalEvent;
use vb_storage::recovery::{PendingActionRows, ReplayedRowCounts};

/// What the rows of a run are judged against. All of it is known behind its first rows and
/// never changes.
#[derive(Clone, Copy)]
pub(in crate::runtime) struct RunFacts<'a> {
    pub(in crate::runtime) run: RunId,
    pub(in crate::runtime) admission: &'a crate::admission::RunAdmission,
    pub(in crate::runtime) workflow_digest: WorkflowDigest,
    pub(in crate::runtime) origin: Option<u64>,
    pub(in crate::runtime) recovered: &'a RecoveryArtifactWorkflow,
    pub(in crate::runtime) action_abis: &'a [(vb_core::ActionId, WorkflowDigest)],
}

/// Everything that recovery reads in the rows of a run besides the replay of its steps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::runtime) struct RunRows {
    pub(in crate::runtime) abi: ActionAbiRows,
    pub(in crate::runtime) tenant: RunTenant,
    pub(in crate::runtime) bytes: JournalBytes,
    pub(in crate::runtime) token: HighestToken,
    pub(in crate::runtime) issued: IssuedActions,
    pub(in crate::runtime) action_attempts: ActionAttempts,
    pub(in crate::runtime) collect: CollectRows,
    pub(in crate::runtime) gates: GateRows,
    pub(in crate::runtime) bound_gates: BoundGateRows,
    pub(super) run_attempts: attempts::OwnedAttemptRows,
    pub(super) immediate: immediate_retry::ImmediateRetryRows,
    pub(super) retried: retried_run::RetriedRows,
    pub(in crate::runtime) timer: retry_recovery::RetryTimerRows,
    pub(in crate::runtime) tickets: PendingTickets,
    pub(in crate::runtime) suspended: SuspensionRows,
    pub(in crate::runtime) charge: ChargeRows,
    pub(in crate::runtime) timer_charge: ChargeRows,
    pub(in crate::runtime) counts: ReplayedRowCounts,
    pub(in crate::runtime) pending_actions: PendingActionRows,
    pub(in crate::runtime) ending: RunEnding,
    pub(in crate::runtime) newest_start: NewestStart,
}

impl Default for RunRows {
    fn default() -> Self {
        Self {
            abi: ActionAbiRows::default(),
            tenant: RunTenant::default(),
            bytes: JournalBytes::default(),
            token: HighestToken::default(),
            issued: IssuedActions::default(),
            action_attempts: ActionAttempts::default(),
            collect: CollectRows::default(),
            gates: GateRows::default(),
            bound_gates: BoundGateRows::default(),
            run_attempts: attempts::OwnedAttemptRows::default(),
            immediate: immediate_retry::ImmediateRetryRows::default(),
            retried: retried_run::RetriedRows::default(),
            timer: retry_recovery::RetryTimerRows::default(),
            tickets: PendingTickets::default(),
            suspended: SuspensionRows::default(),
            charge: ChargeRows::new(AccountingScope::Summary),
            timer_charge: ChargeRows::new(AccountingScope::RetryTimerCheckpoint),
            counts: ReplayedRowCounts::default(),
            pending_actions: PendingActionRows::default(),
            ending: RunEnding::default(),
            newest_start: NewestStart::default(),
        }
    }
}

impl RunRows {
    /// Nothing for a run in its first attempt.
    pub(super) fn retried_run(&self) -> RuntimeResult<Option<RetriedRun>> {
        self.abi.verdict()?;
        self.retried.prove()
    }

    pub(super) fn validate_attempts(
        &self,
        workflow: &CompiledWorkflow,
        inputs: &crate::recovery::RecoveredRetainedInputs,
    ) -> RuntimeResult<()> {
        self.immediate.validate(workflow)?;
        self.run_attempts.validate(workflow, inputs)
    }

    pub(super) fn read(events: &[JournalEvent], facts: &RunFacts<'_>) -> Self {
        let mut rows = Self::default();
        for event in events {
            rows.push(event, facts);
        }
        rows
    }

    pub(super) fn push(&mut self, row: &JournalEvent, facts: &RunFacts<'_>) {
        let plan = &facts.recovered.workflow;
        self.tenant.push(row);
        self.bytes.push(row);
        self.token.push(row);
        self.issued.push(row);
        self.action_attempts.push(row);
        self.collect.push(row);
        self.gates.push(row);
        self.bound_gates.push(row);
        self.suspended.push(row);
        self.counts.push(row);
        self.pending_actions.push(row);
        self.ending.push(row);
        self.newest_start.push(row);
        self.abi.push(row, facts.action_abis);
        self.run_attempts.push(row, plan);
        self.immediate.push(row, plan);
        self.tickets.push(row, facts.run, plan, facts.action_abis);
        self.charge.push(row, plan);
        self.timer_charge.push(row, plan);
        self.push_checkpoints(row, facts);
    }

    /// The readers that compare a stored checkpoint with what the others read so far.
    fn push_checkpoints(&mut self, row: &JournalEvent, facts: &RunFacts<'_>) {
        let accounts = retried_run::Accounts {
            bytes: self.bytes,
            collect: &self.collect,
            tenant: self.tenant,
        };
        self.retried.push(row, facts, accounts);
        self.timer.push(row, facts, self.tenant.tenant());
    }
}
