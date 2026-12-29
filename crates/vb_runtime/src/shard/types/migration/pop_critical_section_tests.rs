mod pop_critical_section_tests {
    use super::*;
    use std::sync::TryLockError;

    fn inspect(run: u64) -> ShardCommand {
        ShardCommand::Inspect {
            run: RunId::new(run),
            correlation: run,
        }
    }

    #[test]
    fn raw_slot_is_not_freed_outside_the_complete_index_critical_section()
    -> proptest::test_runner::TestCaseResult {
        let queue = ShardCommandQueue::new(1)?;
        queue.enqueue_with_limit(inspect(1), Some(1))?;
        let pending_capacity = ShardCommandQueue::lock_or_recover(&queue.pending).capacity();
        let admitted_capacity =
            ShardCommandQueue::lock_or_recover(&queue.admitted_depth).capacity();
        let mut raw_len = None;
        let mut pending_locked = false;
        let mut depth_locked = false;
        let mut submissions_locked = false;
        let dequeued = queue.pop_unfenced_queued_observed(|| {
            raw_len = Some(queue.inner.len());
            pending_locked = matches!(queue.pending.try_lock(), Err(TryLockError::WouldBlock));
            depth_locked = matches!(
                queue.admitted_depth.try_lock(),
                Err(TryLockError::WouldBlock)
            );
            submissions_locked = matches!(
                queue.pending_submissions.try_lock(),
                Err(TryLockError::WouldBlock)
            );
        });
        proptest::prop_assert_eq!(raw_len, Some(0));
        proptest::prop_assert!(pending_locked);
        proptest::prop_assert!(depth_locked);
        proptest::prop_assert!(submissions_locked);
        proptest::prop_assert!(
            matches!(dequeued, Some(QueuedShardCommand { command, quota: None, ticket: None }) if command == inspect(1)),
            "assertion failed: {}",
            stringify!(
                matches!(dequeued, Some(QueuedShardCommand { command, quota: None, ticket: None }) if command == inspect(1))
            )
        );
        proptest::prop_assert_eq!(queue.pending_for(RunId::new(1)), 0);
        proptest::prop_assert_eq!(ShardCommandQueue::lock_or_recover(&queue.pending).len(), 0);
        proptest::prop_assert_eq!(
            ShardCommandQueue::lock_or_recover(&queue.admitted_depth).len(),
            0
        );
        proptest::prop_assert_eq!(
            ShardCommandQueue::lock_or_recover(&queue.pending_submissions).len(),
            0
        );
        queue.enqueue_with_limit(inspect(2), Some(1))?;
        proptest::prop_assert_eq!(queue.pending_for(RunId::new(2)), 1);
        proptest::prop_assert_eq!(queue.pop(), Some(inspect(2)));
        proptest::prop_assert_eq!(queue.pending_for(RunId::new(2)), 0);
        proptest::prop_assert_eq!(
            ShardCommandQueue::lock_or_recover(&queue.pending).capacity(),
            pending_capacity
        );
        proptest::prop_assert_eq!(
            ShardCommandQueue::lock_or_recover(&queue.admitted_depth).capacity(),
            admitted_capacity
        );
        proptest::prop_assert_eq!((queue.len(), queue.is_empty()), (0, true));
        Ok(())
    }

    #[test]
    fn empty_pop_skips_observer_and_releases_index_guards() -> proptest::test_runner::TestCaseResult
    {
        let queue = ShardCommandQueue::new(1)?;
        let mut observed = false;
        proptest::prop_assert_eq!(
            queue
                .pop_unfenced_queued_observed(|| observed = true)
                .map(|queued| queued.command),
            None
        );
        proptest::prop_assert!(!observed);
        proptest::prop_assert_eq!(
            queue
                .pending
                .try_lock()
                .map_err(|error| proptest::test_runner::TestCaseError::fail(format!(
                    "pending lock unavailable: {error}"
                )))?
                .len(),
            0
        );
        proptest::prop_assert_eq!(
            queue
                .admitted_depth
                .try_lock()
                .map_err(|error| proptest::test_runner::TestCaseError::fail(format!(
                    "admitted_depth lock unavailable: {error}"
                )))?
                .len(),
            0
        );
        proptest::prop_assert_eq!(
            queue
                .pending_submissions
                .try_lock()
                .map_err(|error| proptest::test_runner::TestCaseError::fail(format!(
                    "pending_submissions lock unavailable: {error}"
                )))?
                .len(),
            0
        );
        queue.enqueue(inspect(3))?;
        proptest::prop_assert_eq!(queue.pop(), Some(inspect(3)));
        Ok(())
    }
}
