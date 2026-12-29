//! Terminal histories require a summary, not a live activation.
use super::{
    RecoveryArtifactWorkflow, RecoveryPrefixEvidence, RunId, RunRows, Runtime, RuntimeError,
    RuntimeResult, action_abis, retried_run, terminal_inputs,
};

impl Runtime {
    pub(super) fn terminal_recovery_product(
        journal: &vb_storage::FjallJournal,
        run: RunId,
        prefix: &RecoveryPrefixEvidence,
        recovered: &RecoveryArtifactWorkflow,
        origin: Option<u64>,
    ) -> RuntimeResult<Option<crate::recovery::RuntimeRecoveryProduct>> {
        let events = prefix.events.as_slice();
        if !crate::recovery::run_is_currently_terminal(events) {
            return Ok(None);
        }
        let summary = Self::terminal_summary(journal, run, prefix, recovered, origin)?;
        Ok(Some(
            crate::recovery::RuntimeRecoveryProduct::cannot_resume_terminal(summary),
        ))
    }

    fn terminal_summary(
        journal: &vb_storage::FjallJournal,
        run: RunId,
        prefix: &RecoveryPrefixEvidence,
        recovered: &RecoveryArtifactWorkflow,
        origin: Option<u64>,
    ) -> RuntimeResult<vb_storage::recovery::RecoveryRuntimeSummary> {
        use vb_storage::recovery::{
            RecoveryError, replay::summary::apply::summarize_with_workflow,
        };
        let events = prefix.events.as_slice();
        match summarize_with_workflow(events, &recovered.workflow) {
            Ok(hydration) => Ok(hydration.summary()),
            Err(RecoveryError::NonIdempotentActionBlocked { .. })
                if retried_run::was_retried(events) =>
            {
                Self::retried_terminal_summary(journal, run, prefix, recovered, origin)
            }
            Err(error) => Err(RuntimeError::Recovery {
                error: error.to_string(),
            }),
        }
    }

    fn retried_terminal_summary(
        journal: &vb_storage::FjallJournal,
        run: RunId,
        prefix: &RecoveryPrefixEvidence,
        recovered: &RecoveryArtifactWorkflow,
        origin: Option<u64>,
    ) -> RuntimeResult<vb_storage::recovery::RecoveryRuntimeSummary> {
        let rows = terminal_rows(run, prefix, recovered, origin)?;
        let inputs = terminal_inputs(journal, run, prefix, recovered)?;
        let settled = retried_run::settled_rows(&prefix.events);
        let _replayed = match rows.retried.prove()? {
            Some(retried) => retried.replay(settled, &recovered.workflow, &inputs)?,
            // Every failed run ends in a checkpoint, used or not.
            None => Self::recover_owned_seed_evidence(settled, &recovered.workflow, &inputs)?
                .ok_or(RuntimeError::InvalidRecoveryHydration)?,
        };
        Ok(rows.counts.summary())
    }
}

/// The readings of a run that is over, if its tickets were made for its actions.
fn terminal_rows(
    run: RunId,
    prefix: &RecoveryPrefixEvidence,
    recovered: &RecoveryArtifactWorkflow,
    origin: Option<u64>,
) -> RuntimeResult<RunRows> {
    let expected = action_abis(recovered)?;
    let facts = prefix.facts(run, recovered, origin, &expected);
    let rows = RunRows::read(&prefix.events, &facts);
    rows.abi.verdict()?;
    Ok(rows)
}
