use vb_core::{CompiledNodeKind, CompiledWorkflow, Deadline, WorkflowDigest};

/// The plan an earlier compiler stored for a wait on an event alone. Compiling one is
/// refused now, but stored plans and their runs must still be recovered.
pub(crate) fn without_wait_timeout(
    workflow: &CompiledWorkflow,
) -> Result<CompiledWorkflow, Box<dyn std::error::Error>> {
    let mut parts = workflow.to_parts();
    let mut stripped = 0_usize;
    for node in &mut parts.nodes {
        if let CompiledNodeKind::WaitEvent { timeout_slot, .. } = &mut node.kind {
            *timeout_slot = Deadline::Unset;
            stripped += 1;
        }
    }
    if stripped != 1 {
        return Err(format!("expected one event wait, got {stripped}").into());
    }
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    let canonical = postcard::to_allocvec(&parts)?;
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&canonical).into());
    Ok(CompiledWorkflow::try_from_parts(parts)?)
}
