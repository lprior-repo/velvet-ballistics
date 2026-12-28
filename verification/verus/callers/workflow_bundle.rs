const CALLS: [&str; 3] = ["bundle_limits::bound_to", "bundle_limits::blob_cap", "bundle_limits::admits"];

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
