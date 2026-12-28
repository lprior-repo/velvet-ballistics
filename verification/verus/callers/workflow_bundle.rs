const CALLS: [&str; 4] = ["bundle_limits::bound_to", "bundle_limits::blob_cap", "bundle_limits::admits", "bundle_limits::before"];

#[path = "crates/vb_core/src/root_bundle/validation.rs"]
mod validation {
fn phase1_cap_nonzero_equal(
    checkpoint: &ValueStoreCheckpointV1,
    workflow: &CompiledWorkflow,
) -> Result<(), OwnedRootBundleError> {
    let checkpoint_cap = checkpoint.max_arena_entries;
    let workflow_max = u64::from(workflow.resource_contract().max_slots);

    if !super::bundle_limits::bound_to(checkpoint_cap, workflow_max) {
        return Err(OwnedRootBundleError::CapMismatch {
            checkpoint_cap,
            workflow_max_slots: workflow_max,
        });
    }

    Ok(())
}
fn phase2_arena_count(
    checkpoint: &ValueStoreCheckpointV1,
    workflow: &CompiledWorkflow,
) -> Result<(), OwnedRootBundleError> {
    let counts = arena_counts(checkpoint)?;
    let total = checked_arena_count(counts)?;
    let cap = u64::from(workflow.resource_contract().max_slots);

    if !super::bundle_limits::admits(total, cap) {
        return Err(OwnedRootBundleError::ArenaLimit {
            count: total,
            limit: cap,
        });
    }

    Ok(())
}
fn compute_blob_limit(workflow_cap: u64) -> Result<u64, OwnedRootBundleError> {
    let max = u64::try_from(MAX_BLOB_BYTES_PER_VALUE).map_err(|_| {
        OwnedRootBundleError::Checkpoint(CoreError::InternalInvariantViolation {
            reason: "MAX_BLOB_BYTES_PER_VALUE exceeds u64".into(),
        })
    })?;
    Ok(super::bundle_limits::blob_cap(workflow_cap, max))
}
fn validate_blob(blob: &[u8], index: usize, limit: u64) -> Result<(), OwnedRootBundleError> {
    let blob_id = convert_blob_index(index)?;
    let blob_len = convert_blob_len(blob.len())?;
    if !super::bundle_limits::admits(blob_len, limit) {
        return Err(OwnedRootBundleError::BlobLimit {
            blob: blob_id,
            len: blob_len,
            limit,
        });
    }
    Ok(())
}
}

#[path = "crates/vb_core/src/root_bundle/graph/arena.rs"]
mod arena {
fn node_from_index(layout: &Layout, index: usize) -> Result<ArenaNode, OwnedRootBundleError> {
    if !super::super::bundle_limits::before(index, layout.total) {
        return Err(invariant());
    }
    if super::super::bundle_limits::before(index, layout.list_offset) {
        return node_symbol(index);
    }
    if super::super::bundle_limits::before(index, layout.object_offset) {
        return node_list(relative(index, layout.list_offset)?);
    }
    if super::super::bundle_limits::before(index, layout.blob_offset) {
        return node_object(relative(index, layout.object_offset)?);
    }
    node_blob(relative(index, layout.blob_offset)?)
}
}
