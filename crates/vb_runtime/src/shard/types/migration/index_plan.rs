use crate::{RuntimeError, RuntimeResult};
use vb_core::RunId;

#[path = "merge_kernel.rs"]
mod merge_kernel;
#[path = "move_kernel.rs"]
pub(crate) mod move_kernel;
use merge_kernel::Merge;
pub(crate) use merge_kernel::MigrationRunCounts;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tighter_source_history_applies_to_existing_target_backlog() {
        let run = RunId::new(81_101);
        let target = MigrationRunCounts {
            pending: 2,
            submissions: 1,
            retained_depth: Some(8),
        };
        let source = MigrationRunCounts {
            pending: 1,
            submissions: 1,
            retained_depth: Some(2),
        };
        assert_eq!(
            plan_migration_run_counts(run, target, source, None),
            Err(RuntimeError::PerRunQueueDepthExceeded {
                run,
                pending: 2,
                limit: 2
            })
        );
        assert_eq!(target.pending, 2);
        assert_eq!(source.pending, 1);
    }

    #[test]
    fn exact_depth_and_duplicate_submission_counts_are_preserved() {
        let run = RunId::new(81_102);
        let target = MigrationRunCounts {
            pending: 2,
            submissions: 1,
            retained_depth: Some(8),
        };
        let source = MigrationRunCounts {
            pending: 1,
            submissions: 1,
            retained_depth: Some(3),
        };
        assert_eq!(
            plan_migration_run_counts(run, target, source, Some(4)),
            Ok(MigrationRunCounts {
                pending: 3,
                submissions: 2,
                retained_depth: Some(3)
            })
        );
    }

    #[test]
    fn queue_capacity_and_count_overflow_fail_closed() {
        assert_eq!(check_migration_queue_capacity(2, 1, 3), Ok(()));
        assert_eq!(
            check_migration_queue_capacity(2, 2, 3),
            Err(RuntimeError::QueueFull)
        );
        assert_eq!(
            check_migration_queue_capacity(usize::MAX, 1, usize::MAX),
            Err(RuntimeError::QueueFull)
        );
        let run = RunId::new(81_103);
        let full = MigrationRunCounts {
            pending: u32::MAX,
            submissions: 0,
            retained_depth: None,
        };
        let one = MigrationRunCounts { pending: 1, ..full };
        assert_eq!(
            plan_migration_run_counts(run, full, one, None),
            Err(RuntimeError::PerRunQueueDepthExceeded {
                run,
                pending: u32::MAX,
                limit: u32::MAX
            })
        );
    }

    #[test]
    fn invalid_source_and_destination_depth_are_explicit() {
        let run = RunId::new(81_104);
        let empty = MigrationRunCounts {
            pending: 0,
            submissions: 0,
            retained_depth: None,
        };
        assert_eq!(
            plan_migration_run_counts(run, empty, empty, None),
            Err(RuntimeError::UnsupportedOperation {
                operation: "migration_queue_index_invariant"
            })
        );
        let source = MigrationRunCounts {
            pending: 1,
            submissions: 2,
            retained_depth: None,
        };
        assert_eq!(
            plan_migration_run_counts(run, empty, source, None),
            Err(RuntimeError::UnsupportedOperation {
                operation: "migration_queue_index_invariant"
            })
        );
        let source = MigrationRunCounts {
            pending: 1,
            submissions: 1,
            retained_depth: None,
        };
        assert_eq!(
            plan_migration_run_counts(run, empty, source, Some(0)),
            Err(RuntimeError::PerRunQueueDepthExceeded {
                run,
                pending: 0,
                limit: 0
            })
        );
        assert_eq!(
            plan_migration_run_counts(run, empty, source, None),
            Ok(source)
        );
        assert_eq!(
            plan_migration_run_counts(run, empty, source, Some(1)),
            Ok(MigrationRunCounts {
                retained_depth: Some(1),
                ..source
            })
        );
    }
}
