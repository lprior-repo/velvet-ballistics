//! Choose seed evidence and decide whether a pending timer needs its own replay.
use super::{
    CompiledWorkflow, NonZeroU16, RecoveredSeedEvidence, RecoveryPrefixEvidence, RetriedRun,
    RunRows, Runtime, RuntimeError, RuntimeResult, retry_recovery,
};

/// What a live run's state is recovered from.
pub(super) enum SeedSource<'a> {
    Any,
    /// The step of this ticket ran before, so only a replay may dispatch it.
    Owned(vb_core::ActionTicket),
    Retried(&'a RetriedRun),
    /// A replay of all rows that ran beside their readers, and the attempt that it reached.
    Beside(Box<RuntimeResult<RecoveredSeedEvidence>>, NonZeroU16),
}

impl<'a> SeedSource<'a> {
    pub(super) fn after(
        timer: retry_recovery::TimerRecovery,
        retried: Option<&'a RetriedRun>,
        replayed: Option<RuntimeResult<RecoveredSeedEvidence>>,
    ) -> Self {
        if let Some(replayed) = replayed {
            let attempt = retried.map_or(NonZeroU16::MIN, RetriedRun::attempt);
            return Self::Beside(Box::new(replayed), attempt);
        }
        match (retried, timer) {
            (Some(retried), _) => Self::Retried(retried),
            (None, retry_recovery::TimerRecovery::LaterInvocation(ticket)) => Self::Owned(ticket),
            (None, _) => Self::Any,
        }
    }

    pub(super) fn evidence(
        self,
        events: &[vb_storage::JournalEvent],
        workflow: &CompiledWorkflow,
        inputs: &crate::recovery::RecoveredRetainedInputs,
    ) -> RuntimeResult<RecoveredSeedEvidence> {
        match self {
            Self::Any => Runtime::recover_seed_evidence(events, workflow, inputs),
            Self::Retried(run) => run.replay(events, workflow, inputs),
            Self::Beside(replayed, run_attempt) => Ok(RecoveredSeedEvidence {
                run_attempt,
                ..(*replayed)?
            }),
            Self::Owned(ticket) => Runtime::recover_owned_seed_evidence(events, workflow, inputs)?
                .ok_or_else(|| RuntimeError::Recovery {
                    error: vb_storage::recovery::RecoveryError::NonIdempotentActionBlocked {
                        action: ticket.action,
                        step: ticket.step,
                    }
                    .to_string(),
                }),
        }
    }
}

impl Runtime {
    /// The summary cannot follow an operator retry or an immediate retry before
    /// a pending timer. A replay of those rows then stands in for it.
    pub(super) fn replay_rows_before_timer(
        prefix: &RecoveryPrefixEvidence,
        read: &RunRows,
        workflow: &CompiledWorkflow,
        inputs: &crate::recovery::RecoveredRetainedInputs,
        retried: Option<&RetriedRun>,
    ) -> RuntimeResult<bool> {
        use vb_storage::recovery::replay::summary::derive::recover_checkpoint_prefix_summary;
        let Some(rows) = retry_recovery::rows_before_timer(prefix, read) else {
            return Ok(false);
        };
        if let Some(retried) = retried {
            return retried.replay(rows, workflow, inputs).map(|_| true);
        }
        if recover_checkpoint_prefix_summary(rows, workflow).is_ok() {
            return Ok(false);
        }
        Ok(vb_storage::recovery::replay_owned_for_each(
            rows,
            workflow,
            inputs.initial_inputs(),
            inputs.store_checkpoint().as_ref(),
        )
        .is_ok_and(|replay| replay.is_some()))
    }
}
