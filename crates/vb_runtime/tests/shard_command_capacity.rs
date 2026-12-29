#![forbid(unsafe_code)]

#[macro_use]
#[path = "../../vb_storage/src/test_assertions.rs"]
mod test_assertions;

use vb_runtime::RuntimeError;
use vb_runtime::shard::{ShardCommand, types::ShardCommandQueue};

#[test]
fn capacity_tracks_rejection_and_slot_reuse() -> test_assertions::TestResult {
    for capacity in [1, 3, 8] {
        let queue = ShardCommandQueue::new(capacity)?;
        for _ in 0..3 {
            for available in (1..=capacity).rev() {
                check_assert_eq!(queue.remaining_capacity(), available);
                check_condition!(!queue.is_full());
                queue.enqueue(ShardCommand::Shutdown)?;
            }
            check_condition!(queue.is_full());
            check_assert_eq!(queue.remaining_capacity(), 0);
            check_assert_eq!(
                queue.enqueue(ShardCommand::Shutdown),
                Err(RuntimeError::QueueFull)
            );
            check_condition!(queue.is_full());
            check_assert_eq!(queue.remaining_capacity(), 0);
            for available in 1..=capacity {
                check_condition!(matches!(queue.pop(), Some(ShardCommand::Shutdown)));
                check_condition!(!queue.is_full());
                check_assert_eq!(queue.remaining_capacity(), available);
            }
            check_condition!(queue.pop().is_none());
        }
    }
    Ok(())
}
