const CALLS: [&str; 1] = ["progress::advances"];
#[path = "crates/vb_core/src/workflow/forward_edges.rs"]
mod forward_edges {
fn validate_forward_target(target: StepIdx, ci: usize, cid: StepIdx) -> Result<(), WorkflowError> {
    if progress::advances(ci, target.as_usize()) {
        Ok(())
    } else {
        Err(WorkflowError::BackwardEdge {
            from: cid,
            to: target,
        })
    }
}
}
