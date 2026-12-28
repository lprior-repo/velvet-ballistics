use crate::RuntimeError;
use crate::shard::types::{ShardCommand, ShardCommandQueue};
use proptest::{prop_assert, prop_assert_eq, test_runner::TestCaseResult};
use vb_core::RunId;

#[test]
fn full_queue_preserves_fifo_and_checks_run_depth_first() -> TestCaseResult {
    let run = RunId::new(7);
    let other = RunId::new(8);
    let cancel = |run| ShardCommand::Cancel { run, reason: None };
    for capacity in [1, 2] {
        let queue = ShardCommandQueue::new(capacity)?;
        let check = |len, pending| -> TestCaseResult {
            prop_assert_eq!(queue.capacity(), capacity);
            prop_assert_eq!(queue.len(), len);
            prop_assert_eq!(queue.is_full(), len == capacity);
            prop_assert_eq!(queue.remaining_capacity(), capacity - len);
            prop_assert_eq!(queue.pending_for(run), pending);
            prop_assert_eq!(queue.pending_for(other), 0);
            Ok(())
        };
        check(0, 0)?;
        queue.enqueue(ShardCommand::Shutdown)?;
        check(1, 0)?;
        if capacity == 2 {
            queue.enqueue(cancel(run))?;
            check(2, 1)?;
            prop_assert_eq!(
                queue.enqueue_with_limit(cancel(run), Some(1)),
                Err(RuntimeError::PerRunQueueDepthExceeded {
                    run,
                    pending: 1,
                    limit: 1
                })
            );
            check(2, 1)?;
        }
        let pending = u32::from(capacity == 2);
        prop_assert_eq!(queue.enqueue(cancel(other)), Err(RuntimeError::QueueFull));
        check(capacity, pending)?;
        prop_assert!(matches!(queue.pop(), Some(ShardCommand::Shutdown)));
        check(capacity - 1, pending)?;
        if capacity == 2 {
            let next = queue.pop();
            prop_assert_eq!(next.as_ref().and_then(ShardCommand::run_id), Some(run));
        }
        check(0, 0)?;
        prop_assert!(queue.pop().is_none());
    }
    Ok(())
}
