#![forbid(unsafe_code)]

#[path = "product/source_store.rs"]
mod source_store;

use core::num::NonZeroU16;
use vb_core::frame::RunFrame;
use vb_core::ids::{RunId, WorkflowDigest};
use vb_storage::EventSeq;
use vb_storage::recovery::{RecoveryCannotResumeState, RecoveryRuntimeSummary};

use super::boundary::{RecoveredRunBoundary, RecoveredRunBoundaryKind};

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RuntimeRecoveryProduct {
    SummaryOnly(SummaryRecoveryProduct),
    CannotResume(NonResumableRecoveryProduct),
    Resumable(Box<ResumableRecoveryProduct>),
}

impl RuntimeRecoveryProduct {
    #[must_use]
    pub(crate) const fn cannot_resume(
        summary: RecoveryRuntimeSummary,
        state: RecoveryCannotResumeState,
    ) -> Self {
        Self::CannotResume(NonResumableRecoveryProduct {
            summary,
            state,
            reason: None,
        })
    }

    #[must_use]
    pub(crate) const fn cannot_resume_terminal(summary: RecoveryRuntimeSummary) -> Self {
        Self::cannot_resume_with_reason(summary, "terminal_state")
    }

    #[must_use]
    pub(crate) const fn cannot_resume_with_reason(
        summary: RecoveryRuntimeSummary,
        reason: &'static str,
    ) -> Self {
        Self::CannotResume(NonResumableRecoveryProduct {
            summary,
            state: RecoveryCannotResumeState::RESUMABLE,
            reason: Some(reason),
        })
    }

    #[must_use]
    pub(crate) fn resumable(product: ResumableRecoveryProduct) -> Self {
        Self::Resumable(Box::new(product))
    }

    #[must_use]
    pub const fn summary(&self) -> RecoveryRuntimeSummary {
        match self {
            Self::SummaryOnly(product) => product.summary(),
            Self::CannotResume(product) => product.summary(),
            Self::Resumable(product) => product.summary(),
        }
    }

    #[must_use]
    pub const fn is_resumable(&self) -> bool {
        matches!(self, Self::Resumable(_))
    }

    #[must_use]
    pub const fn cannot_resume_reason(&self) -> Option<&'static str> {
        match self {
            Self::CannotResume(product) => Some(product.reason()),
            Self::SummaryOnly(_) | Self::Resumable(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SummaryRecoveryProduct {
    summary: RecoveryRuntimeSummary,
}

impl SummaryRecoveryProduct {
    #[must_use]
    pub const fn summary(&self) -> RecoveryRuntimeSummary {
        self.summary
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NonResumableRecoveryProduct {
    summary: RecoveryRuntimeSummary,
    state: RecoveryCannotResumeState,
    reason: Option<&'static str>,
}

impl NonResumableRecoveryProduct {
    #[must_use]
    pub const fn summary(&self) -> RecoveryRuntimeSummary {
        self.summary
    }

    #[must_use]
    pub const fn state(&self) -> RecoveryCannotResumeState {
        self.state
    }

    #[must_use]
    pub const fn reason(&self) -> &'static str {
        match self.reason {
            Some(reason) => reason,
            None => self.state.unsupported_reason(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumableRecoveryProduct {
    run: RunId,
    summary: RecoveryRuntimeSummary,
    frame: RunFrame,
    artifact_digest: WorkflowDigest,
    workflow_digest: WorkflowDigest,
    next_seq: EventSeq,
    collect_states: crate::primitives::collect::CollectStates,
    boundary: RecoveredRunBoundary,
    retry_checkpoint: Option<crate::run_checkpoint::RunCheckpointV1>,
    open_gates: Vec<crate::shard::types::OpenGate>,
    bound_open_gates: Vec<crate::shard::types::BoundOpenGate>,
    admission: crate::admission::RunAdmission,
    restored_store: Option<vb_core::value_store::ValueStoreCheckpointV1>,
    run_started_millis: Option<u64>,
    run_attempt: NonZeroU16,
    recovered_action_attempts: Option<Box<[u16]>>,
    recovered_journal_bytes_written: Option<u64>,
    recovered_issued: crate::shard::Issued,
    recovered_tenant: Option<vb_core::ids::TenantId>,
    recovered_fencing_token: Option<u64>,
}

impl ResumableRecoveryProduct {
    /// Full scalar replay can leave the source store implicit until shard
    /// installation. Name that exact store here, after classification, so the
    /// product itself agrees with replay from a pause. Never replace replayed
    /// or retained values, and never give retry state a second store.
    pub(crate) fn materialize_source_store(
        &mut self,
        workflow: &vb_core::CompiledWorkflow,
    ) -> crate::RuntimeResult<()> {
        if !source_store::needs_source(
            self.restored_store.is_some(),
            self.retry_checkpoint.is_some(),
        ) {
            return Ok(());
        }
        let mut store = vb_core::ValueStore::with_max_slots(workflow.resource_contract().max_slots);
        if let Some(metadata) = workflow.source_metadata() {
            vb_core::workflow::source_metadata::seed_source_symbols(metadata, &mut store)?;
        }
        self.restored_store = Some(store.checkpoint_v1());
        Ok(())
    }

    #[must_use]
    pub(crate) fn new(parts: ResumableRecoveryParts) -> Self {
        Self {
            run: parts.run,
            summary: parts.summary,
            frame: parts.frame,
            artifact_digest: parts.artifact_digest,
            workflow_digest: parts.workflow_digest,
            next_seq: parts.next_seq,
            collect_states: parts.collect_states,
            boundary: parts.boundary,
            retry_checkpoint: parts.retry_checkpoint,
            open_gates: parts.open_gates,
            bound_open_gates: parts.bound_open_gates,
            admission: parts.admission,
            restored_store: parts.restored_store,
            run_started_millis: parts.run_started_millis,
            run_attempt: parts.run_attempt,
            recovered_action_attempts: parts.recovered_action_attempts,
            recovered_journal_bytes_written: parts.recovered_journal_bytes_written,
            recovered_issued: parts.recovered_issued,
            recovered_tenant: parts.recovered_tenant,
            recovered_fencing_token: parts.recovered_fencing_token,
        }
    }

    #[must_use]
    pub const fn run_id(&self) -> RunId {
        self.run
    }

    #[must_use]
    pub const fn summary(&self) -> RecoveryRuntimeSummary {
        self.summary
    }

    #[must_use]
    pub const fn boundary_kind(&self) -> RecoveredRunBoundaryKind {
        self.boundary.kind()
    }

    #[must_use]
    pub fn pending_action_ticket(&self) -> Option<vb_core::ActionTicket> {
        self.boundary
            .pending_action_ticket()
            .map(|ticket| ticket.ticket())
    }

    #[must_use]
    pub(crate) fn into_recover_command(self) -> crate::shard::types::RecoverRunCommand {
        let command = crate::shard::types::RecoverRunCommand::new(
            self.run,
            self.frame,
            self.artifact_digest,
            self.workflow_digest,
            self.next_seq,
            self.collect_states,
            self.boundary,
        )
        .with_open_gates(self.open_gates)
        .with_bound_open_gates(self.bound_open_gates)
        .with_validated_admission(self.admission)
        .with_restored_store(self.restored_store)
        .with_recovered_accounting(
            self.run_started_millis,
            self.recovered_action_attempts,
            self.recovered_journal_bytes_written,
        )
        .with_recovered_tenant(self.recovered_tenant)
        .with_recovered_issued(self.recovered_issued)
        .with_recovered_fencing_token(self.recovered_fencing_token)
        .with_run_attempt(self.run_attempt);
        Self::attach_retry_checkpoint(command, self.retry_checkpoint)
    }

    fn attach_retry_checkpoint(
        command: crate::shard::types::RecoverRunCommand,
        retry_checkpoint: Option<crate::run_checkpoint::RunCheckpointV1>,
    ) -> crate::shard::types::RecoverRunCommand {
        match retry_checkpoint {
            Some(checkpoint) => command.with_retry_checkpoint(checkpoint),
            None => command,
        }
    }
}

pub(crate) struct ResumableRecoveryParts {
    pub(crate) run: RunId,
    pub(crate) summary: RecoveryRuntimeSummary,
    pub(crate) frame: RunFrame,
    pub(crate) artifact_digest: WorkflowDigest,
    pub(crate) workflow_digest: WorkflowDigest,
    pub(crate) next_seq: EventSeq,
    pub(crate) collect_states: crate::primitives::collect::CollectStates,
    pub(crate) boundary: RecoveredRunBoundary,
    pub(crate) retry_checkpoint: Option<crate::run_checkpoint::RunCheckpointV1>,
    pub(crate) open_gates: Vec<crate::shard::types::OpenGate>,
    pub(crate) bound_open_gates: Vec<crate::shard::types::BoundOpenGate>,
    pub(crate) admission: crate::admission::RunAdmission,
    pub(crate) restored_store: Option<vb_core::value_store::ValueStoreCheckpointV1>,
    pub(crate) run_started_millis: Option<u64>,
    pub(crate) run_attempt: NonZeroU16,
    pub(crate) recovered_action_attempts: Option<Box<[u16]>>,
    pub(crate) recovered_journal_bytes_written: Option<u64>,
    pub(crate) recovered_issued: crate::shard::Issued,
    pub(crate) recovered_tenant: Option<vb_core::ids::TenantId>,
    pub(crate) recovered_fencing_token: Option<u64>,
}
