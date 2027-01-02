use super::*;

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

    /// End the run `seconds` after its accepted start. The admission event stores the
    /// limit, so a recovered run keeps it. A limit can only become shorter.
    pub fn with_run_time_limit(mut self, seconds: core::num::NonZeroU64) -> Self {
        if let Some(budget) = self.budget.as_mut() {
            budget.max_run_time_seconds = budget.max_run_time_seconds.min(seconds.get());
        }
        self
    }

    pub fn with_granted_capabilities(mut self, grants: CapabilitySet) -> Self {
        self.granted_capabilities = grants;
        self
    }
}

#[test]
fn a_run_time_limit_is_only_ever_lowered() -> Result<(), Box<dyn std::error::Error>> {
    let submission = || crate::inputs::submission_tests::submission(RuntimePolicy::Strict, 73);
    let seconds = |submission: &RunSubmission| submission.budget.map(|b| b.max_run_time_seconds);
    let planned = seconds(&submission()?);
    let limited = submission()?.with_run_time_limit(core::num::NonZeroU64::MIN);
    let raised = submission()?.with_run_time_limit(core::num::NonZeroU64::MAX);
    check_condition!(planned.is_some_and(|planned| planned > 1));
    check_assert_eq!(seconds(&limited), Some(1));
    check_assert_eq!(seconds(&raised), planned);
    Ok(())
}
