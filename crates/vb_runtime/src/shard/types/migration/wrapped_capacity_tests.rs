use super::*;
use crate::test_assertions::TestResult;

fn occupancy(queue: &ShardCommandQueue, held: usize, free: usize) -> TestResult {
    check_assert_eq!(queue.len(), held);
    check_assert_eq!(queue.remaining_capacity(), free);
    check_assert_eq!(queue.is_full(), free == 0);
    check_assert_eq!(held.checked_add(free), Some(queue.capacity()));
    Ok(())
}

fn wrapped_source() -> TestResult<ShardCommandQueue> {
    let queue = ShardCommandQueue::new(3)?;
    for id in [1, 2, 3] {
        queue.enqueue(inspect(91, id))?;
    }
    // Keep the ring nonempty across two complete laps.
    for (old, next) in [(1, 4), (2, 5), (3, 6), (4, 7), (5, 8), (6, 9), (7, 10)] {
        check_assert_eq!(pop_correlation(&queue), Some(old));
        occupancy(&queue, 2, 1)?;
        queue.enqueue(inspect(91, next))?;
        occupancy(&queue, 3, 0)?;
    }
    check_assert_eq!(queue.enqueue(inspect(91, 11)), Err(RuntimeError::QueueFull));
    check_assert_eq!(queue.pending_for(RunId::new(91)), 3);
    Ok(queue)
}

#[test]
fn wrapped_full_source_keeps_capacity_until_transfer_commits() -> TestResult {
    let mut source = wrapped_source()?;
    let mut target = ShardCommandQueue::new(5)?;
    for id in [1, 2, 3, 4, 5] {
        target.enqueue(inspect(92, id))?;
    }
    for id in [1, 2, 3] {
        check_assert_eq!(pop_correlation(&target), Some(id));
    }
    source.stage_migration_source()?;
    target.prepare_migration_target(&source)?;
    occupancy(&source, 3, 0)?;
    occupancy(&target, 2, 3)?;
    for (held, free) in [(3, 2), (4, 1)] {
        check_assert_eq!(
            source
                .migration
                .stage
                .transfer_front(QueuePush(&target.inner)),
            TransferProgress::Accepted
        );
        occupancy(&source, 3, 0)?;
        occupancy(&target, held, free)?;
    }
    target.rollback_migration_pair(&mut source)?;
    occupancy(&source, 3, 0)?;
    occupancy(&target, 2, 3)?;
    retry_and_drain(source, target)
}

fn retry_and_drain(mut source: ShardCommandQueue, mut target: ShardCommandQueue) -> TestResult {
    source.stage_migration_source()?;
    target.prepare_migration_target(&source)?;
    target.transfer_staged_migration(&mut source)?;
    occupancy(&source, 0, 3)?;
    occupancy(&target, 5, 0)?;
    check_assert_eq!(source.pending_for(RunId::new(91)), 0);
    check_assert_eq!(target.pending_for(RunId::new(91)), 3);
    for (id, held, free) in [(4, 4, 1), (5, 3, 2), (8, 2, 3), (9, 1, 4), (10, 0, 5)] {
        check_assert_eq!(pop_correlation(&target), Some(id));
        occupancy(&target, held, free)?;
    }
    check_condition!(target.pop().is_none());
    Ok(())
}
