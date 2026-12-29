//! Read the durable prefix and bind its identity and admission to the recovered plan.
use super::{
    AdmissionRows, RecoveryArtifactWorkflow, RecoveryPrefixEvidence, RowsRead, RunId, Runtime,
    RuntimeError, RuntimeResult, WorkflowDigest,
};
use crate::recovery::readers::read;

impl Runtime {
    pub(super) fn recovery_prefix_evidence(
        events: Vec<vb_storage::JournalEvent>,
    ) -> RuntimeResult<RecoveryPrefixEvidence> {
        let (workflow_digest, next_seq) = Self::recovery_prefix_identity(&events)?;
        let admissions = read(AdmissionRows::default(), &events);
        let admission = admissions
            .admission()
            .ok_or(RuntimeError::RecoveryCannotResume {
                reason: String::from("admission_missing"),
            })?;
        Ok(RecoveryPrefixEvidence {
            events,
            admissions,
            admission,
            workflow_digest,
            next_seq,
            run_started_millis: None,
            timer_rows_replayed: false,
        })
    }

    fn recovery_prefix_identity(
        events: &[vb_storage::JournalEvent],
    ) -> RuntimeResult<(WorkflowDigest, vb_storage::EventSeq)> {
        if events.is_empty() {
            return Self::empty_recovery_prefix_identity(events);
        }
        Self::durable_recovery_prefix_identity(events)
    }

    fn empty_recovery_prefix_identity(
        events: &[vb_storage::JournalEvent],
    ) -> RuntimeResult<(WorkflowDigest, vb_storage::EventSeq)> {
        let seed = Self::recover_frame_seed_from_events(events)?;
        Ok((
            Self::recovery_workflow_digest(&seed)?,
            Self::next_recovery_sequence(&seed.summary())?,
        ))
    }

    fn durable_recovery_prefix_identity(
        events: &[vb_storage::JournalEvent],
    ) -> RuntimeResult<(WorkflowDigest, vb_storage::EventSeq)> {
        let rows = read(RowsRead::default(), events);
        Ok((rows.workflow()?, rows.next_seq()?))
    }

    #[cfg(test)]
    pub(crate) fn place_behind(
        events: &[vb_storage::JournalEvent],
    ) -> RuntimeResult<vb_storage::EventSeq> {
        read(RowsRead::default(), events).next_seq()
    }

    pub(super) fn load_recovery_events(
        journal: &vb_storage::FjallJournal,
        run: RunId,
    ) -> RuntimeResult<Vec<vb_storage::JournalEvent>> {
        journal
            .events_for_run_full(run)
            .map_err(RuntimeError::from_recovery_read)
    }

    fn recover_frame_seed_from_events(
        events: &[vb_storage::JournalEvent],
    ) -> RuntimeResult<vb_storage::recovery::RecoveryFrameSeedProduct> {
        vb_storage::recovery::recover_runtime_frame_seed_from_events(events).map_err(|error| {
            RuntimeError::Recovery {
                error: error.to_string(),
            }
        })
    }

    fn recovery_workflow_digest(
        seed: &vb_storage::recovery::RecoveryFrameSeedProduct,
    ) -> RuntimeResult<WorkflowDigest> {
        seed.summary()
            .workflow
            .ok_or(RuntimeError::RecoveryCannotResume {
                reason: String::from("workflow_digest_missing_from_recovery_summary"),
            })
    }

    fn next_recovery_sequence(
        summary: &vb_storage::recovery::RecoveryRuntimeSummary,
    ) -> RuntimeResult<vb_storage::EventSeq> {
        summary
            .last_seq
            .get()
            .checked_add(1)
            .map(vb_storage::EventSeq::new)
            .ok_or_else(|| RuntimeError::from(vb_storage::JournalError::SequenceOverflow))
    }

    pub(super) fn validate_recovery_admission(
        run: RunId,
        runtime_policy: vb_core::RuntimePolicy,
        prefix: &RecoveryPrefixEvidence,
        recovered: &RecoveryArtifactWorkflow,
    ) -> RuntimeResult<()> {
        crate::recovery::validate_recovered_admission_evidence(
            crate::recovery::RecoveredAdmissionEvidence {
                context: crate::recovery::RecoveredAdmissionContext {
                    run,
                    expected_workflow: prefix.workflow_digest,
                    runtime_policy,
                },
                admission: &prefix.admission,
                artifact: &recovered.artifact,
                workflow: &recovered.workflow,
            },
        )
    }
}
