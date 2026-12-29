use super::owned::SubmissionInputs;
use super::{OwnedRunInputsRecordV1, RunInputsRecord};
use crate::{
    AcceptedArtifact, CompiledIrRecord, EventSeq, FjallJournal, JournalError, JournalEvent,
    RunHeaderRecord, WorkflowSourceRecord,
};
use vb_core::{AggregateResourceBudget, CapabilitySet, RuntimePolicy};
mod catalog;
mod issuance;
mod storage_submission_identity;
mod submission_origin;
pub use catalog::ExecutorCatalogSubmissionContext;

pub struct RunSubmission {
    source: WorkflowSourceRecord,
    artifact: AcceptedArtifact,
    inputs: SubmissionInputs,
    header: RunHeaderRecord,
    budget: Option<AggregateResourceBudget>,
    budget_origin_millis: Option<u64>,
    granted_capabilities: CapabilitySet,
}

impl RunSubmission {
    pub fn new(
        source: WorkflowSourceRecord,
        artifact: AcceptedArtifact,
        inputs: RunInputsRecord,
        header: RunHeaderRecord,
    ) -> Result<Self, JournalError> {
        let workflow = crate::admission::verify_accepted_artifact(&artifact)?;
        let budget = AggregateResourceBudget::from_workflow(&workflow)
            .map_err(|_| JournalError::ArtifactMalformed)?;
        let budget_origin_millis = header.accepted_at_ms;
        let submission = Self {
            source,
            artifact,
            inputs: SubmissionInputs::Scalar(inputs),
            header,
            budget: Some(budget),
            budget_origin_millis: Some(budget_origin_millis),
            granted_capabilities: CapabilitySet::empty(),
        };
        submission.validate_binding()?;
        Ok(submission)
    }

    pub fn owned(
        source: WorkflowSourceRecord,
        artifact: AcceptedArtifact,
        inputs: OwnedRunInputsRecordV1,
        header: RunHeaderRecord,
    ) -> Result<Self, JournalError> {
        let workflow = crate::admission::verify_accepted_artifact(&artifact)?;
        let budget = AggregateResourceBudget::from_workflow(&workflow)
            .map_err(|_| JournalError::ArtifactMalformed)?;
        let submission = Self {
            source,
            artifact,
            inputs: SubmissionInputs::Owned(inputs),
            budget: Some(budget),
            budget_origin_millis: Some(header.accepted_at_ms),
            header,
            granted_capabilities: CapabilitySet::empty(),
        };
        submission.validate_binding()?;
        Ok(submission)
    }

    pub fn with_granted_capabilities(mut self, grants: CapabilitySet) -> Self {
        self.granted_capabilities = grants;
        self
    }

    fn validate_binding(&self) -> Result<(), JournalError> {
        self.validate_identities()?;
        crate::journal::verify_content_digest(&self.source.source, &self.source.digest.as_bytes())?;
        let workflow = crate::admission::verify_accepted_artifact(&self.artifact)?;
        self.validate_workflow_binding(&workflow)
    }

    fn validate_workflow_binding(
        &self,
        workflow: &vb_core::CompiledWorkflow,
    ) -> Result<(), JournalError> {
        let inputs = self.inputs.validate_workflow(workflow);
        let policy = inputs.is_ok()
            && crate::admission::compute_policy_digest(workflow)? == self.artifact.policy_digest;
        if !crate::row_binding::bound(inputs.is_ok(), policy) {
            inputs?;
            return Err(JournalError::PayloadDigestMismatch);
        }
        Ok(())
    }

    fn validate_identities(&self) -> Result<(), JournalError> {
        crate::keys::run_header_key(self.header.run)?;
        let digest = crate::admission::accepted_artifact_digest(&self.artifact)?;
        if !storage_submission_identity::coherent(
            digest == self.artifact.digest,
            digest == self.artifact.verification.digest,
            digest == self.inputs.artifact_digest(),
            self.header.run == self.inputs.run(),
            self.header.compiled_digest == self.inputs.workflow_digest(),
            self.source.digest == self.inputs.source_digest(),
            self.artifact.source_digest == self.inputs.workflow_digest(),
        ) {
            return Err(JournalError::PayloadDigestMismatch);
        }
        Ok(())
    }

    fn ir_compat_decision(&self) -> crate::compat::CompatDecision {
        crate::compat::decide_boundary(
            crate::compat::artifact_ir_version_inputs(self.artifact.artifact_version),
            crate::compat::schema_version_digest(self.artifact.artifact_version),
            crate::compat::schema_version_digest(crate::compat::CURRENT_IR_VERSION),
        )
    }

    fn validate_policy(&self, policy: RuntimePolicy) -> Result<(), JournalError> {
        self.validate_policy_requirements(policy)?;
        if !crate::submission_policy::exact_grants(self.artifact.required_capabilities.len(), 0) {
            return Err(JournalError::CapabilityDenied);
        }
        crate::admission::verify_accepted_artifact_for_policy(&self.artifact, policy)?;
        Ok(())
    }

    fn validate_policy_requirements(&self, policy: RuntimePolicy) -> Result<(), JournalError> {
        use crate::submission_policy::Requirement;
        let known = matches!(
            policy,
            RuntimePolicy::Relaxed | RuntimePolicy::Journaled | RuntimePolicy::Strict
        );
        match crate::submission_policy::requirement(known, policy == RuntimePolicy::Relaxed) {
            Requirement::Refuse => return Err(JournalError::AdmissionRequired),
            Requirement::Relaxed => return Ok(()),
            Requirement::CheckLive => {
                let decision = self.ir_compat_decision();
                if decision.authorize_live_effect().is_err() {
                    return Err(JournalError::ArtifactVersionIncompatible {
                        held: self.artifact.artifact_version,
                        required: crate::compat::CURRENT_IR_VERSION,
                        class: decision.class,
                    });
                }
            }
        }
        Ok(())
    }

    fn commit(
        &self,
        journal: &FjallJournal,
        policy: RuntimePolicy,
        guard: &std::sync::MutexGuard<'_, ()>,
    ) -> Result<(), JournalError> {
        let (next, issued) = self.prepare_issued(journal)?;
        let mut batch = journal.batch();
        batch.put_artifact_sequence(next)?;
        issued.stage(&mut batch)?;
        issued.stage_acceptance(&mut batch, policy)?;
        match policy {
            RuntimePolicy::Strict => batch.strict().commit_locked(guard),
            _ => batch.commit_locked(guard),
        }
    }

    fn stage(&self, batch: &mut crate::JournalWriteBatch<'_>) -> Result<(), JournalError> {
        batch.put_workflow_source(&self.source)?;
        let ir =
            postcard::to_allocvec(&self.artifact).map_err(JournalError::PostcardEncodeFailed)?;
        batch.put_compiled_ir(&CompiledIrRecord {
            digest: self.artifact.digest,
            ir,
        })?;
        self.inputs.stage(batch)?;
        batch.put_run_header(&self.header)?;
        batch.put_workflow_index(self.header.workflow_id, self.header.run)?;
        batch.put_status_index(
            crate::IndexStatusState::Submitted,
            self.header.accepted_at_ms,
            self.header.run,
        )
    }

    fn stage_acceptance(
        &self,
        batch: &mut crate::JournalWriteBatch<'_>,
        policy: RuntimePolicy,
    ) -> Result<(), JournalError> {
        if policy == RuntimePolicy::Relaxed {
            return Ok(());
        }
        batch.append_event(&self.accepted_event())?;
        batch.append_event(&self.admission_event(policy))?;
        batch.append_event(&self.compatibility_event())?;
        if let Some(started_millis) = self.budget_origin_millis {
            batch.append_event(&JournalEvent::RunBudgetOriginEvent {
                run: self.header.run,
                seq: EventSeq::new(3),
                started_millis,
            })?;
        }
        Ok(())
    }

    fn compatibility_event(&self) -> JournalEvent {
        JournalEvent::CompatibilityDecisionEvent {
            run: self.header.run,
            seq: EventSeq::new(2),
            decision: self.ir_compat_decision(),
        }
    }

    fn accepted_event(&self) -> JournalEvent {
        JournalEvent::RunAccepted {
            run: self.header.run,
            seq: EventSeq::new(0),
            workflow: self.header.compiled_digest,
        }
    }

    fn admission_event(&self, policy: RuntimePolicy) -> JournalEvent {
        match self.budget {
            Some(budget) => JournalEvent::RunAdmissionBudget {
                run: self.header.run,
                seq: EventSeq::new(1),
                artifact_digest: self.artifact.digest,
                input_digest: crate::RunInputBinding::Digest(self.inputs.input_digest()),
                policy_pin: crate::RunPolicyPin::Pinned(self.artifact.policy_digest),
                granted_capabilities: self.granted_capabilities.clone(),
                policy,
                budget,
            },
            None => JournalEvent::RunAdmission {
                input_digest: crate::RunInputBinding::Digest(self.inputs.input_digest()),
                run: self.header.run,
                seq: EventSeq::new(1),
                artifact_digest: self.artifact.digest,
                policy_pin: crate::RunPolicyPin::Pinned(self.artifact.policy_digest),
                granted_capabilities: self.granted_capabilities.clone(),
                policy,
            },
        }
    }
}

impl FjallJournal {
    pub fn commit_run_submission(
        &self,
        submission: &RunSubmission,
        policy: RuntimePolicy,
    ) -> Result<(), JournalError> {
        self.commit_run_submission_validated(submission, policy, None)
    }

    fn commit_run_submission_validated(
        &self,
        submission: &RunSubmission,
        policy: RuntimePolicy,
        catalog: Option<&crate::executor::ExecutorCatalog>,
    ) -> Result<(), JournalError> {
        let guard = self
            .write_lock
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;
        validate_submission_origin(submission)?;
        match catalog {
            Some(catalog) => submission.validate_policy_with_executor_catalog(policy, catalog)?,
            None => submission.validate_policy(policy)?,
        }
        if self.run_header(submission.header.run)?.is_some()
            || self
                .run_inputs
                .contains_key(crate::keys::run_header_key(submission.header.run)?)?
            || !self.events_for_run(submission.header.run)?.is_empty()
        {
            return Err(JournalError::RunAlreadyExists);
        }
        submission.commit(self, policy, &guard)
    }
}

fn validate_submission_origin(submission: &RunSubmission) -> Result<(), JournalError> {
    let Some(origin) = submission.budget_origin_millis else {
        return Ok(());
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| JournalError::ClockUnavailable)?;
    let now = u64::try_from(now.as_millis()).map_err(|_| JournalError::InvalidConfig {
        field: "run_budget_origin",
        reason: "clock_overflow",
    })?;
    if !submission_origin::has_started(origin, now) {
        return Err(JournalError::InvalidConfig {
            field: "run_budget_origin",
            reason: "future",
        });
    }
    Ok(())
}

#[cfg(test)]
#[path = "issuance_regressions.rs"]
mod issuance_regressions;
