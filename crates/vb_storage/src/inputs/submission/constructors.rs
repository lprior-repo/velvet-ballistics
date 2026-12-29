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

    pub fn with_granted_capabilities(mut self, grants: CapabilitySet) -> Self {
        self.granted_capabilities = grants;
        self
    }
}
