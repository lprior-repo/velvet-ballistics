const CALLS: [&str; 1] = ["submission_identity::matches_digest"];

#[path = "crates/vb_ipc/src/server/handlers/runs.rs"]
mod runs {
fn resolve_submission(
    submit: &SubmitRunPayload,
    resolver: &mut dyn WorkflowResolver,
) -> Result<ResolvedSubmission, IpcResponse> {
    let workflow = resolver
        .resolve_workflow(submit.workflow)
        .map_err(|error| match error {
            WorkflowResolutionError::Required => IpcResponse::WorkflowResolutionRequired,
            WorkflowResolutionError::NotFound | WorkflowResolutionError::InvalidArtifact => {
                IpcResponse::WorkflowResolutionUnsupported
            }
        })?;
    if !super::submission_identity::matches_digest(
        &workflow.digest().as_bytes(),
        &submit.workflow.as_bytes(),
    ) {
        return Err(IpcResponse::WorkflowDigestMismatch);
    }
    let inputs = map_submit_inputs(&workflow, &submit.input)?;
    let contracts = resolver.resolve_action_contracts(&workflow);
    let grants = resolver.resolve_capability_grants(&workflow);
    Ok(ResolvedSubmission {
        workflow,
        inputs,
        contracts,
        grants,
    })
}
}
