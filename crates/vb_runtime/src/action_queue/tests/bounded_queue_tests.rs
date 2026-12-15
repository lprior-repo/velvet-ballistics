use crate::action_queue::BoundedActionCompletionQueue;
use crate::action_queue::{ActionQueueCapacity, ActionQueueError, InvalidActionQueueCapacity};
use vb_core::action::ActionTicket;
use vb_core::ids::{ActionId, RunId, SeqNo, StepIdx};

fn make_ticket(seq: u32) -> ActionTicket {
    ActionTicket {
        run: RunId::new(1),
        step: StepIdx::new(0),
        seq: SeqNo::new(u64::from(seq)),
        action: ActionId::new(1),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: seq as u128,
        capacity: 1,
        fencing_token: 0,
    }
}

fn make_ticket_with_action(seq: u32, action: u16) -> ActionTicket {
    ActionTicket {
        run: RunId::new(1),
        step: StepIdx::new(0),
        seq: SeqNo::new(u64::from(seq)),
        action: ActionId::new(action),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: seq as u128,
        capacity: 1,
        fencing_token: 0,
    }
}

#[test]
fn bounded_action_queue_new_with_capacity_stores_capacity() -> proptest::test_runner::TestCaseResult
{
    let queue = BoundedActionCompletionQueue::new(10)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.capacity(), 10);
    Ok(())
}

#[test]
fn bounded_action_queue_new_with_small_capacity_stores_capacity()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(1)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.capacity(), 1);
    Ok(())
}

#[test]
fn bounded_action_queue_new_with_large_capacity_stores_capacity()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(1024)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.capacity(), 1024);
    Ok(())
}

#[test]
fn bounded_action_queue_new_with_zero_capacity_returns_invalid_capacity_error()
-> proptest::test_runner::TestCaseResult {
    let result = BoundedActionCompletionQueue::new(0);
    proptest::prop_assert_eq!(
        result
            .err()
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?,
        ActionQueueError::InvalidCapacity {
            requested: 0,
            reason: InvalidActionQueueCapacity::Zero
        }
    );
    Ok(())
}

#[test]
fn bounded_action_queue_new_is_empty() -> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(5)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.len(), 0);
    proptest::prop_assert!(queue.is_empty());
    Ok(())
}

#[test]
fn bounded_action_queue_new_has_full_remaining_capacity() -> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(8)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.remaining_capacity(), 8);
    Ok(())
}

#[test]
fn bounded_action_queue_new_is_not_full() -> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(3)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert!(!queue.is_full());
    Ok(())
}

#[test]
fn bounded_action_queue_enqueue_single_item_succeeds() -> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(3)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let ticket = make_ticket(0);
    let result = queue.enqueue(ticket);
    proptest::prop_assert_eq!(result, Ok(()));
    Ok(())
}

#[test]
fn bounded_action_queue_enqueue_increments_len() -> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(5)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.len(), 0);
    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.len(), 1);
    queue
        .enqueue(make_ticket(1))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.len(), 2);
    Ok(())
}

#[test]
fn bounded_action_queue_enqueue_below_capacity_succeeds() -> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(4)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(1))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.len(), 2);
    let result = queue.enqueue(make_ticket(2));
    proptest::prop_assert_eq!(result, Ok(()));
    proptest::prop_assert_eq!(queue.len(), 3);
    Ok(())
}

#[test]
fn bounded_action_queue_enqueue_at_exactly_one_below_capacity_succeeds()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(5)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    for i in 0..4 {
        queue
            .enqueue(make_ticket(i))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    }
    proptest::prop_assert_eq!(queue.len(), 4);
    let result = queue.enqueue(make_ticket(5));
    proptest::prop_assert_eq!(result, Ok(()));
    proptest::prop_assert_eq!(queue.len(), 5);
    Ok(())
}

#[test]
fn bounded_action_queue_len_increments_per_enqueue() -> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(10)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    for i in 0..3 {
        proptest::prop_assert_eq!(queue.len(), i);
        queue
            .enqueue(make_ticket(i as u32))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        proptest::prop_assert_eq!(queue.len(), i + 1);
    }
    Ok(())
}

#[test]
fn bounded_action_queue_returns_queue_full_error_when_enqueue_at_capacity()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(3)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    for i in 0..3 {
        queue
            .enqueue(make_ticket(i))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    }
    proptest::prop_assert_eq!(queue.len(), 3);
    let result = queue.enqueue(make_ticket(100));
    proptest::prop_assert_eq!(
        result,
        Err(ActionQueueError::QueueFull {
            capacity: ActionQueueCapacity::new_unchecked(3)
        })
    );
    proptest::prop_assert_eq!(queue.len(), 3);
    Ok(())
}

#[test]
fn bounded_action_queue_returns_queue_full_error_when_enqueue_single_element_at_capacity_one()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(1)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.len(), 1);
    let result = queue.enqueue(make_ticket(1));
    proptest::prop_assert_eq!(
        result,
        Err(ActionQueueError::QueueFull {
            capacity: ActionQueueCapacity::new_unchecked(1)
        })
    );
    Ok(())
}

#[test]
fn bounded_action_queue_enqueue_past_capacity_returns_queue_full_error()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(2)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(1))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let result = queue.enqueue(make_ticket(2));
    proptest::prop_assert_eq!(
        result,
        Err(ActionQueueError::QueueFull {
            capacity: ActionQueueCapacity::new_unchecked(2)
        })
    );
    proptest::prop_assert_eq!(queue.len(), 2);
    Ok(())
}

#[test]
fn bounded_action_queue_queue_full_error_contains_correct_capacity()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(7)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    for i in 0..7 {
        queue
            .enqueue(make_ticket(i))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    }
    let result = queue.enqueue(make_ticket(99));
    match result {
        Err(ActionQueueError::QueueFull { capacity }) => {
            proptest::prop_assert_eq!(capacity.get(), 7);
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected QueueFull {{ capacity: 7 }}, got {:?}",
                other
            )));
        }
    }
    Ok(())
}

#[test]
fn bounded_action_queue_dequeue_returns_none_when_empty() -> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(4)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let result = queue.dequeue();
    proptest::prop_assert_eq!(result, None);
    Ok(())
}

#[test]
fn bounded_action_queue_dequeue_returns_fifo_order() -> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(3)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket_with_action(0, 10))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket_with_action(1, 20))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket_with_action(2, 30))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let first = queue.dequeue();
    let second = queue.dequeue();
    let third = queue.dequeue();
    proptest::prop_assert_eq!(first.map(|t| t.seq.get()), Some(0));
    proptest::prop_assert_eq!(second.map(|t| t.seq.get()), Some(1));
    proptest::prop_assert_eq!(third.map(|t| t.seq.get()), Some(2));
    Ok(())
}

#[test]
fn bounded_action_queue_dequeue_decrements_len() -> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(5)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(1))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.len(), 2);

    proptest::prop_assert!(queue.dequeue().is_some());
    proptest::prop_assert_eq!(queue.len(), 1);

    proptest::prop_assert!(queue.dequeue().is_some());
    proptest::prop_assert_eq!(queue.len(), 0);
    Ok(())
}

#[test]
fn bounded_action_queue_dequeue_from_full_queue_returns_item()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(2)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(1))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert!(queue.is_full());

    let result = queue.dequeue();
    proptest::prop_assert!(result.is_some());
    proptest::prop_assert_eq!(
        result
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))?
            .seq
            .get(),
        0
    );
    Ok(())
}

#[test]
fn bounded_action_queue_dequeue_allows_re_enqueue() -> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(2)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .dequeue()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))?;
    proptest::prop_assert_eq!(queue.len(), 0);

    queue
        .enqueue(make_ticket(1))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.len(), 1);

    let result = queue.dequeue();
    proptest::prop_assert!(result.is_some());
    proptest::prop_assert_eq!(
        result
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))?
            .seq
            .get(),
        1
    );
    Ok(())
}

#[test]
fn bounded_action_queue_dequeue_from_empty_returns_none() -> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(4)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let result = queue.dequeue();
    proptest::prop_assert_eq!(result, None);
    Ok(())
}

#[test]
fn bounded_action_queue_is_empty_true_when_new() -> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(5)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert!(queue.is_empty());
    Ok(())
}

#[test]
fn bounded_action_queue_is_empty_false_after_enqueue() -> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(5)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert!(!queue.is_empty());
    Ok(())
}

#[test]
fn bounded_action_queue_is_empty_true_after_drain() -> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(3)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(1))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert!(queue.dequeue().is_some());
    proptest::prop_assert!(queue.dequeue().is_some());
    proptest::prop_assert!(queue.is_empty());
    Ok(())
}

#[test]
fn bounded_action_queue_is_full_false_when_empty() -> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(4)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert!(!queue.is_full());
    Ok(())
}

#[test]
fn bounded_action_queue_is_full_true_when_at_capacity() -> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(3)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(1))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(2))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert!(queue.is_full());
    Ok(())
}

#[test]
fn bounded_action_queue_is_full_false_when_below_capacity() -> proptest::test_runner::TestCaseResult
{
    let queue = BoundedActionCompletionQueue::new(3)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(1))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert!(!queue.is_full());
    Ok(())
}

#[test]
fn bounded_action_queue_capacity_one_is_full_after_single_enqueue()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(1)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert!(!queue.is_full());
    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert!(queue.is_full());
    Ok(())
}

#[test]
fn bounded_action_queue_remaining_capacity_equals_capacity_when_empty()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(16)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.remaining_capacity(), 16);
    Ok(())
}

#[test]
fn bounded_action_queue_remaining_capacity_is_zero_when_full()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(4)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    for i in 0..4 {
        queue
            .enqueue(make_ticket(i))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    }
    proptest::prop_assert_eq!(queue.remaining_capacity(), 0);
    Ok(())
}

#[test]
fn bounded_action_queue_remaining_capacity_decrements_after_enqueue()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(8)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(1))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(2))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.remaining_capacity(), 5);
    Ok(())
}

#[test]
fn bounded_action_queue_remaining_capacity_increments_after_dequeue()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(8)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(1))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(2))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert!(queue.dequeue().is_some());
    proptest::prop_assert_eq!(queue.remaining_capacity(), 6);
    Ok(())
}

#[test]
fn bounded_action_queue_remaining_capacity_partial_fills_correctly()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(10)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(1))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(2))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.remaining_capacity(), 7);
    Ok(())
}

#[test]
fn bounded_action_queue_remaining_capacity_after_drain_equals_capacity()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(5)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(1))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert!(queue.dequeue().is_some());
    proptest::prop_assert!(queue.dequeue().is_some());
    proptest::prop_assert_eq!(queue.remaining_capacity(), 5);
    Ok(())
}

#[test]
fn bounded_action_queue_emits_backpressure_warning_at_80_percent_capacity()
-> proptest::test_runner::TestCaseResult {
    let (queue, rx) = BoundedActionCompletionQueue::with_backpressure(10)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    for i in 0..7 {
        queue
            .enqueue(make_ticket(i))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    }
    queue
        .enqueue(make_ticket(7))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let warning = rx.recv_timeout(std::time::Duration::from_millis(100));
    proptest::prop_assert!(warning.is_ok());
    let w = warning?;
    proptest::prop_assert_eq!(w.depth, 8);
    proptest::prop_assert_eq!(w.capacity, 10);
    Ok(())
}

#[test]
fn bounded_action_queue_emits_backpressure_warning_just_above_80_percent()
-> proptest::test_runner::TestCaseResult {
    let (queue, rx) = BoundedActionCompletionQueue::with_backpressure(10)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    for i in 0..8 {
        queue
            .enqueue(make_ticket(i))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    }
    let drained_warning = rx.try_recv();
    proptest::prop_assert!(drained_warning.is_ok());
    queue
        .enqueue(make_ticket(8))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let warning = rx.recv_timeout(std::time::Duration::from_millis(100));
    proptest::prop_assert!(warning.is_ok());
    let w = warning?;
    proptest::prop_assert_eq!(w.depth, 9);
    proptest::prop_assert_eq!(w.capacity, 10);
    Ok(())
}

#[test]
fn bounded_action_queue_does_not_emit_warning_below_80_percent()
-> proptest::test_runner::TestCaseResult {
    let (queue, rx) = BoundedActionCompletionQueue::with_backpressure(10)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    for i in 0..7 {
        queue
            .enqueue(make_ticket(i))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    }
    queue
        .enqueue(make_ticket(7))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let threshold_warning = rx.try_recv();
    proptest::prop_assert!(threshold_warning.is_ok());
    let (queue2, rx2) = BoundedActionCompletionQueue::with_backpressure(10)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    for i in 0..7 {
        queue2
            .enqueue(make_ticket(i))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    }
    let result2 = rx2.try_recv();
    proptest::prop_assert_eq!(result2, Err(std::sync::mpsc::TryRecvError::Empty));
    Ok(())
}

#[test]
fn bounded_action_queue_backpressure_warning_contains_depth_and_capacity()
-> proptest::test_runner::TestCaseResult {
    let (queue, rx) = BoundedActionCompletionQueue::with_backpressure(5)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    for i in 0..4 {
        queue
            .enqueue(make_ticket(i))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    }
    queue
        .enqueue(make_ticket(4))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let warning = rx.recv_timeout(std::time::Duration::from_millis(100));
    proptest::prop_assert!(warning.is_ok());
    let w = warning?;
    proptest::prop_assert_eq!(w.depth, 4);
    proptest::prop_assert_eq!(w.capacity, 5);
    Ok(())
}

#[test]
fn bounded_action_queue_no_backpressure_when_empty() -> proptest::test_runner::TestCaseResult {
    let (_queue, rx) = BoundedActionCompletionQueue::with_backpressure(10)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let result = rx.try_recv();
    proptest::prop_assert_eq!(result, Err(std::sync::mpsc::TryRecvError::Empty));
    Ok(())
}

#[test]
fn bounded_action_queue_backpressure_threshold_is_exclusive()
-> proptest::test_runner::TestCaseResult {
    let (queue, rx) = BoundedActionCompletionQueue::with_backpressure(5)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    for i in 0..3 {
        queue
            .enqueue(make_ticket(i))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    }
    let warning_before_threshold = rx.try_recv();
    proptest::prop_assert_eq!(
        warning_before_threshold,
        Err(std::sync::mpsc::TryRecvError::Empty)
    );

    queue
        .enqueue(make_ticket(3))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let warning = rx.recv_timeout(std::time::Duration::from_millis(100));
    proptest::prop_assert!(warning.is_ok());
    Ok(())
}

#[test]
fn bounded_action_queue_len_is_zero_after_draining_all_items()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(5)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    for i in 0..5 {
        queue
            .enqueue(make_ticket(i))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    }
    proptest::prop_assert!(queue.dequeue().is_some());
    proptest::prop_assert!(queue.dequeue().is_some());
    proptest::prop_assert!(queue.dequeue().is_some());
    proptest::prop_assert!(queue.dequeue().is_some());
    proptest::prop_assert!(queue.dequeue().is_some());
    proptest::prop_assert_eq!(queue.len(), 0);
    proptest::prop_assert!(queue.is_empty());
    proptest::prop_assert_eq!(queue.remaining_capacity(), 5);
    Ok(())
}

#[test]
fn bounded_action_queue_dequeue_returns_none_after_empty() -> proptest::test_runner::TestCaseResult
{
    let queue = BoundedActionCompletionQueue::new(3)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert!(queue.dequeue().is_some());
    let result = queue.dequeue();
    proptest::prop_assert_eq!(result, None);
    Ok(())
}

#[test]
fn bounded_action_queue_multiple_enqueue_dequeue_cycles() -> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(3)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;

    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(1))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(0));
    proptest::prop_assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(1));

    queue
        .enqueue(make_ticket(2))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(3))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(2));
    proptest::prop_assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(3));

    proptest::prop_assert!(queue.is_empty());
    Ok(())
}

#[test]
fn bounded_action_queue_remaining_capacity_equals_capacity_after_drain()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(5)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    for i in 0..5 {
        queue
            .enqueue(make_ticket(i))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    }
    while queue.dequeue().is_some() {}
    proptest::prop_assert_eq!(queue.remaining_capacity(), 5);
    Ok(())
}

#[test]
fn bounded_action_queue_capacity_one_enqueue_first_succeeds()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(1)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let result = queue.enqueue(make_ticket(0));
    proptest::prop_assert_eq!(result, Ok(()));
    proptest::prop_assert_eq!(queue.len(), 1);
    proptest::prop_assert!(queue.is_full());
    Ok(())
}

#[test]
fn bounded_action_queue_capacity_one_enqueue_second_fails() -> proptest::test_runner::TestCaseResult
{
    let queue = BoundedActionCompletionQueue::new(1)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let result = queue.enqueue(make_ticket(1));
    proptest::prop_assert_eq!(
        result,
        Err(ActionQueueError::QueueFull {
            capacity: ActionQueueCapacity::new_unchecked(1)
        })
    );
    Ok(())
}

#[test]
fn bounded_action_queue_capacity_one_dequeue_returns_item() -> proptest::test_runner::TestCaseResult
{
    let queue = BoundedActionCompletionQueue::new(1)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(42))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let result = queue.dequeue();
    proptest::prop_assert!(result.is_some());
    proptest::prop_assert_eq!(
        result
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))?
            .seq
            .get(),
        42
    );
    Ok(())
}

#[test]
fn bounded_action_queue_capacity_one_dequeue_then_requeue() -> proptest::test_runner::TestCaseResult
{
    let queue = BoundedActionCompletionQueue::new(1)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .dequeue()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))?;
    proptest::prop_assert!(queue.is_empty());
    proptest::prop_assert!(!queue.is_full());

    queue
        .enqueue(make_ticket(1))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert!(queue.is_full());
    proptest::prop_assert_eq!(queue.len(), 1);
    Ok(())
}

#[test]
fn bounded_action_queue_large_capacity_tracks_correctly() -> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(1000)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.capacity(), 1000);
    proptest::prop_assert_eq!(queue.remaining_capacity(), 1000);

    for i in 0..500 {
        queue
            .enqueue(make_ticket(i))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    }
    proptest::prop_assert_eq!(queue.len(), 500);
    proptest::prop_assert_eq!(queue.remaining_capacity(), 500);
    Ok(())
}

#[test]
fn bounded_action_queue_large_capacity_backpressure_fires_at_80_percent()
-> proptest::test_runner::TestCaseResult {
    let (queue, rx) = BoundedActionCompletionQueue::with_backpressure(100)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    for i in 0..79 {
        queue
            .enqueue(make_ticket(i))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    }
    let warning_before_threshold = rx.try_recv();
    proptest::prop_assert_eq!(
        warning_before_threshold,
        Err(std::sync::mpsc::TryRecvError::Empty)
    );

    queue
        .enqueue(make_ticket(79))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let warning = rx.recv_timeout(std::time::Duration::from_millis(100));
    proptest::prop_assert!(warning.is_ok());
    Ok(())
}

#[test]
fn bounded_action_queue_invariant_len_plus_remaining_equals_capacity_new()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(7)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.len() + queue.remaining_capacity(), 7);
    Ok(())
}

#[test]
fn bounded_action_queue_invariant_len_plus_remaining_equals_capacity_after_enqueue()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(7)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.len() + queue.remaining_capacity(), 7);
    queue
        .enqueue(make_ticket(1))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.len() + queue.remaining_capacity(), 7);
    Ok(())
}

#[test]
fn bounded_action_queue_invariant_len_plus_remaining_equals_capacity_after_dequeue()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(7)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(1))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert!(queue.dequeue().is_some());
    proptest::prop_assert_eq!(queue.len() + queue.remaining_capacity(), 7);
    Ok(())
}

#[test]
fn bounded_action_queue_invariant_len_plus_remaining_equals_capacity_full()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(7)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    for i in 0..7 {
        queue
            .enqueue(make_ticket(i))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    }
    proptest::prop_assert_eq!(queue.len() + queue.remaining_capacity(), 7);
    Ok(())
}

#[test]
fn bounded_action_queue_invariant_len_plus_remaining_equals_capacity_after_drain()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(7)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    for i in 0..7 {
        queue
            .enqueue(make_ticket(i))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    }
    while queue.dequeue().is_some() {}
    proptest::prop_assert_eq!(queue.len() + queue.remaining_capacity(), 7);
    Ok(())
}

#[test]
fn action_queue_error_queue_full_eq_when_same_capacity() {
    let e1 = ActionQueueError::QueueFull {
        capacity: ActionQueueCapacity::new_unchecked(5),
    };
    let e2 = ActionQueueError::QueueFull {
        capacity: ActionQueueCapacity::new_unchecked(5),
    };
    assert_eq!(e1, e2);
}

#[test]
fn action_queue_error_queue_full_neq_when_different_capacity() {
    let e1 = ActionQueueError::QueueFull {
        capacity: ActionQueueCapacity::new_unchecked(5),
    };
    let e2 = ActionQueueError::QueueFull {
        capacity: ActionQueueCapacity::new_unchecked(7),
    };
    assert_ne!(e1, e2);
}

#[test]
fn action_queue_error_queue_full_debug_contains_capacity() {
    let e = ActionQueueError::QueueFull {
        capacity: ActionQueueCapacity::new_unchecked(3),
    };
    let debug = format!("{:?}", e);
    assert!(debug.contains("3"));
    assert!(debug.contains("QueueFull"));
}

#[test]
fn bounded_action_queue_enqueue_dequeue_roundtrip_single_item()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(5)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let ticket = make_ticket(123);
    queue
        .enqueue(ticket)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;

    let dequeued = queue.dequeue();
    proptest::prop_assert!(dequeued.is_some());
    proptest::prop_assert_eq!(
        dequeued
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))?
            .seq
            .get(),
        123
    );
    Ok(())
}

#[test]
fn bounded_action_queue_enqueue_dequeue_roundtrip_multiple_items()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(5)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    for i in 0..5 {
        queue
            .enqueue(make_ticket(i))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    }

    for i in 0..5 {
        let dequeued = queue.dequeue();
        proptest::prop_assert!(dequeued.is_some());
        proptest::prop_assert_eq!(
            dequeued
                .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))?
                .seq
                .get(),
            i as u64
        );
    }

    proptest::prop_assert!(queue.is_empty());
    Ok(())
}

#[test]
fn bounded_action_queue_enqueue_dequeue_preserves_all_tickets()
-> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(10)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let tickets: Vec<_> = (0..10).map(make_ticket).collect();

    for t in &tickets {
        queue
            .enqueue(t.clone())
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    }

    let mut dequeued = Vec::new();
    while let Some(t) = queue.dequeue() {
        dequeued.push(t);
    }

    proptest::prop_assert_eq!(dequeued.len(), 10);
    for (original, roundtrip) in tickets.iter().zip(dequeued.iter()) {
        proptest::prop_assert_eq!(original.seq, roundtrip.seq);
        proptest::prop_assert_eq!(original.action, roundtrip.action);
    }
    Ok(())
}

#[test]
fn bounded_action_queue_many_items_at_capacity() -> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(100)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    for i in 0..100 {
        queue
            .enqueue(make_ticket(i))
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    }
    proptest::prop_assert!(queue.is_full());
    proptest::prop_assert_eq!(queue.len(), 100);
    proptest::prop_assert_eq!(queue.remaining_capacity(), 0);

    let result = queue.enqueue(make_ticket(999));
    proptest::prop_assert_eq!(
        result,
        Err(ActionQueueError::QueueFull {
            capacity: ActionQueueCapacity::new_unchecked(100)
        })
    );
    Ok(())
}

#[test]
fn bounded_action_queue_interleaved_enqueue_dequeue() -> proptest::test_runner::TestCaseResult {
    let queue = BoundedActionCompletionQueue::new(5)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;

    queue
        .enqueue(make_ticket(0))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(1))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(0));

    queue
        .enqueue(make_ticket(2))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(3))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(1));
    proptest::prop_assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(2));

    queue
        .enqueue(make_ticket(4))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(5))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(3));

    queue
        .enqueue(make_ticket(6))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(7))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    queue
        .enqueue(make_ticket(8))
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert!(queue.is_full());
    queue
        .enqueue(make_ticket(9))
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    Ok(())
}
