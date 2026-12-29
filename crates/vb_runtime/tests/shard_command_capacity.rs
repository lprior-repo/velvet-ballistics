#![forbid(unsafe_code)]

use vb_runtime::RuntimeError;
use vb_runtime::shard::{ShardCommand, types::ShardCommandQueue};

#[test]
fn capacity_tracks_rejection_and_slot_reuse() -> Result<(), RuntimeError> {
    for capacity in [1, 3, 8] {
        let queue = ShardCommandQueue::new(capacity)?;
        for _ in 0..3 {
            for available in (1..=capacity).rev() {
                assert_eq!(queue.remaining_capacity(), available);
                assert!(!queue.is_full());
                queue.enqueue(ShardCommand::Shutdown)?;
            }
            assert!(queue.is_full());
            assert_eq!(queue.remaining_capacity(), 0);
            assert_eq!(
                queue.enqueue(ShardCommand::Shutdown),
                Err(RuntimeError::QueueFull)
            );
            assert!(queue.is_full());
            assert_eq!(queue.remaining_capacity(), 0);
            for available in 1..=capacity {
                assert!(matches!(queue.pop(), Some(ShardCommand::Shutdown)));
                assert!(!queue.is_full());
                assert_eq!(queue.remaining_capacity(), available);
            }
            assert!(queue.pop().is_none());
        }
    }
    Ok(())
}
