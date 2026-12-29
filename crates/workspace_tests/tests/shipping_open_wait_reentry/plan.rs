use vb_core::{CompiledNodeKind, CompiledWorkflow, Deadline, WorkflowDigest};

/// The plan an earlier compiler stored for a wait on an event alone. Compiling one is
/// refused now, but stored plans and their runs must still be recovered. The sources
/// mark such a wait by using the event itself as the timeout.
pub(crate) fn without_wait_timeout(
    workflow: &CompiledWorkflow,
) -> Result<CompiledWorkflow, Box<dyn std::error::Error>> {
    let mut parts = workflow.to_parts();
    let mut stripped = 0_usize;
    for node in &mut parts.nodes {
        if let CompiledNodeKind::WaitEvent {
            event,
            timeout_slot,
        } = &mut node.kind
            && timeout_slot.slot() == Some(*event)
        {
            *timeout_slot = Deadline::Unset;
            stripped = stripped
                .checked_add(1)
                .ok_or("marked wait count overflow")?;
        }
    }
    if stripped != 1 {
        return Err(format!("expected one marked event wait, got {stripped}").into());
    }
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    let canonical = postcard::to_allocvec(&parts)?;
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&canonical).into());
    Ok(CompiledWorkflow::try_from_parts(parts)?)
}
