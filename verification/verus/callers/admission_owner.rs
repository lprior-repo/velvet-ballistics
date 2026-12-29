const CALLS: [&str; 1] = ["admission_owner::bind"];

#[path = "crates/vb_runtime/src/run_checkpoint.rs"]
mod run_checkpoint {
    fn validate_admission(
        admission: &RunAdmission,
        run_id: RunId,
        artifact_digest: WorkflowDigest,
    ) -> Result<(), RunCheckpointV1Error> {
        use admission_owner::Owner;
        match admission_owner::bind(
            admission.run_id().get(),
            run_id.get(),
            admission.artifact_digest() == artifact_digest,
        ) {
            Owner::ForeignRun => Err(RunCheckpointV1Error::AdmissionRunMismatch),
            Owner::ForeignArtifact => Err(RunCheckpointV1Error::ArtifactIdentityMismatch),
            Owner::Bound => Ok(()),
        }
    }
}
