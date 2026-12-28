const CALLS: [&str; 2] = ["merge_kernel::merge", "merge_kernel::queues_fit"];

#[path = "crates/vb_runtime/src/shard/types/migration/index_plan.rs"]
mod index_plan {

pub(crate) fn plan_migration_run_counts(
    run: RunId,
    target: MigrationRunCounts,
    source: MigrationRunCounts,
    destination_depth: Option<u32>,
) -> RuntimeResult<MigrationRunCounts> {
    match merge_kernel::merge(target, source, destination_depth) {
        Merge::Merged(counts) => Ok(counts),
        Merge::Broken => Err(RuntimeError::UnsupportedOperation {
            operation: "migration_queue_index_invariant",
        }),
        Merge::TooDeep(limit) => Err(RuntimeError::PerRunQueueDepthExceeded {
            run,
            pending: target.pending,
            limit,
        }),
    }
}

pub(crate) fn check_migration_queue_capacity(
    target_len: usize,
    source_len: usize,
    target_capacity: usize,
) -> RuntimeResult<()> {
    if merge_kernel::queues_fit(target_len, source_len, target_capacity) {
        Ok(())
    } else {
        Err(RuntimeError::QueueFull)
    }
}
}
