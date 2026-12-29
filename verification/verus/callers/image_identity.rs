const CALLS: [&str; 1] = ["image_identity::classify"];

#[path = "crates/vb_runtime/src/run_checkpoint/support.rs"]
mod support {
    pub(super) fn validate_checkpoint_identity(
        checkpoint: &RunCheckpointV1,
        workflow: &CompiledWorkflow,
        artifact_digest: WorkflowDigest,
    ) -> Result<(), RunCheckpointV1Error> {
        use image_identity::Identity;
        match image_identity::classify(
            checkpoint.version,
            checkpoint.workflow_digest == workflow.digest(),
            checkpoint.artifact_digest == artifact_digest,
            checkpoint.frame.run_id == checkpoint.run_id,
            (checkpoint.frame.states.len(), checkpoint.frame.slots.len()),
            (
                usize::from(workflow.node_count()),
                usize::from(workflow.slot_count()),
            ),
        ) {
            Identity::Version => Err(RunCheckpointV1Error::UnsupportedVersion),
            Identity::Workflow => Err(RunCheckpointV1Error::WorkflowIdentityMismatch),
            Identity::Artifact => Err(RunCheckpointV1Error::ArtifactIdentityMismatch),
            Identity::Run => Err(RunCheckpointV1Error::RunIdentityMismatch),
            Identity::Dimensions => Err(RunCheckpointV1Error::FrameDimensionsMismatch),
            Identity::Matches => Ok(()),
        }
    }
}
