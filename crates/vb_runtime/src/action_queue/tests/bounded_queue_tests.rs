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
fn bounded_action_queue_new_with_capacity_stores_capacity() {
    let queue = BoundedActionCompletionQueue::new(10).unwrap();
    assert_eq!(queue.capacity(), 10);
}

#[test]
fn bounded_action_queue_new_with_small_capacity_stores_capacity() {
    let queue = BoundedActionCompletionQueue::new(1).unwrap();
    assert_eq!(queue.capacity(), 1);
}

#[test]
fn bounded_action_queue_new_with_large_capacity_stores_capacity() {
    let queue = BoundedActionCompletionQueue::new(1024).unwrap();
    assert_eq!(queue.capacity(), 1024);
}

#[test]
fn bounded_action_queue_new_with_zero_capacity_returns_invalid_capacity_error() {
    let result = BoundedActionCompletionQueue::new(0);
    assert_eq!(
        result.unwrap_err(),
        ActionQueueError::InvalidCapacity {
            requested: 0,
            reason: InvalidActionQueueCapacity::Zero
        }
    );
}

#[test]
fn bounded_action_queue_new_is_empty() {
    let queue = BoundedActionCompletionQueue::new(5).unwrap();
    assert_eq!(queue.len(), 0);
    assert!(queue.is_empty());
}

#[test]
fn bounded_action_queue_new_has_full_remaining_capacity() {
    let queue = BoundedActionCompletionQueue::new(8).unwrap();
    assert_eq!(queue.remaining_capacity(), 8);
}

#[test]
fn bounded_action_queue_new_is_not_full() {
    let queue = BoundedActionCompletionQueue::new(3).unwrap();
    assert!(!queue.is_full());
}

#[test]
fn bounded_action_queue_enqueue_single_item_succeeds() {
    let queue = BoundedActionCompletionQueue::new(3).unwrap();
    let ticket = make_ticket(0);
    let result = queue.enqueue(ticket);
    assert_eq!(result, Ok(()));
}

#[test]
fn bounded_action_queue_enqueue_increments_len() {
    let queue = BoundedActionCompletionQueue::new(5).unwrap();
    assert_eq!(queue.len(), 0);
    queue.enqueue(make_ticket(0)).unwrap();
    assert_eq!(queue.len(), 1);
    queue.enqueue(make_ticket(1)).unwrap();
    assert_eq!(queue.len(), 2);
}

#[test]
fn bounded_action_queue_enqueue_below_capacity_succeeds() {
    let queue = BoundedActionCompletionQueue::new(4).unwrap();
    queue.enqueue(make_ticket(0)).unwrap();
    queue.enqueue(make_ticket(1)).unwrap();
    assert_eq!(queue.len(), 2);
    let result = queue.enqueue(make_ticket(2));
    assert_eq!(result, Ok(()));
    assert_eq!(queue.len(), 3);
}

#[test]
fn bounded_action_queue_enqueue_at_exactly_one_below_capacity_succeeds() {
    let queue = BoundedActionCompletionQueue::new(5).unwrap();
    for i in 0..4 {
        queue.enqueue(make_ticket(i)).unwrap();
    }
    assert_eq!(queue.len(), 4);
    let result = queue.enqueue(make_ticket(5));
    assert_eq!(result, Ok(()));
    assert_eq!(queue.len(), 5);
}

#[test]
fn bounded_action_queue_len_increments_per_enqueue() {
    let queue = BoundedActionCompletionQueue::new(10).unwrap();
    for i in 0..3 {
        assert_eq!(queue.len(), i);
        queue.enqueue(make_ticket(i as u32)).unwrap();
        assert_eq!(queue.len(), i + 1);
    }
}

#[test]
fn bounded_action_queue_returns_queue_full_error_when_enqueue_at_capacity() {
    let queue = BoundedActionCompletionQueue::new(3).unwrap();
    for i in 0..3 {
        queue.enqueue(make_ticket(i)).unwrap();
    }
    assert_eq!(queue.len(), 3);
    let result = queue.enqueue(make_ticket(100));
    assert_eq!(
        result,
        Err(ActionQueueError::QueueFull {
            capacity: ActionQueueCapacity::new_unchecked(3)
        })
    );
    assert_eq!(queue.len(), 3);
}

#[test]
fn bounded_action_queue_returns_queue_full_error_when_enqueue_single_element_at_capacity_one() {
    let queue = BoundedActionCompletionQueue::new(1).unwrap();
    queue.enqueue(make_ticket(0)).unwrap();
    assert_eq!(queue.len(), 1);
    let result = queue.enqueue(make_ticket(1));
    assert_eq!(
        result,
        Err(ActionQueueError::QueueFull {
            capacity: ActionQueueCapacity::new_unchecked(1)
        })
    );
}

#[test]
fn bounded_action_queue_enqueue_past_capacity_returns_queue_full_error() {
    let queue = BoundedActionCompletionQueue::new(2).unwrap();
    queue.enqueue(make_ticket(0)).unwrap();
    queue.enqueue(make_ticket(1)).unwrap();
    let result = queue.enqueue(make_ticket(2));
    assert_eq!(
        result,
        Err(ActionQueueError::QueueFull {
            capacity: ActionQueueCapacity::new_unchecked(2)
        })
    );
    assert_eq!(queue.len(), 2);
}

#[test]
fn bounded_action_queue_queue_full_error_contains_correct_capacity() {
    let queue = BoundedActionCompletionQueue::new(7).unwrap();
    for i in 0..7 {
        queue.enqueue(make_ticket(i)).unwrap();
    }
    let result = queue.enqueue(make_ticket(99));
    match result {
        Err(ActionQueueError::QueueFull { capacity }) => {
            assert_eq!(capacity.get(), 7);
        }
        other => panic!("expected QueueFull {{ capacity: 7 }}, got {:?}", other),
    }
}

#[test]
fn bounded_action_queue_dequeue_returns_none_when_empty() {
    let queue = BoundedActionCompletionQueue::new(4).unwrap();
    let result = queue.dequeue();
    assert_eq!(result, None);
}

#[test]
fn bounded_action_queue_dequeue_returns_fifo_order() {
    let queue = BoundedActionCompletionQueue::new(3).unwrap();
    queue.enqueue(make_ticket_with_action(0, 10)).unwrap();
    queue.enqueue(make_ticket_with_action(1, 20)).unwrap();
    queue.enqueue(make_ticket_with_action(2, 30)).unwrap();
    let first = queue.dequeue();
    let second = queue.dequeue();
    let third = queue.dequeue();
    assert_eq!(first.map(|t| t.seq.get()), Some(0));
    assert_eq!(second.map(|t| t.seq.get()), Some(1));
    assert_eq!(third.map(|t| t.seq.get()), Some(2));
}

#[test]
fn bounded_action_queue_dequeue_decrements_len() {
    let queue = BoundedActionCompletionQueue::new(5).unwrap();
    queue.enqueue(make_ticket(0)).unwrap();
    queue.enqueue(make_ticket(1)).unwrap();
    assert_eq!(queue.len(), 2);

    assert!(queue.dequeue().is_some());
    assert_eq!(queue.len(), 1);

    assert!(queue.dequeue().is_some());
    assert_eq!(queue.len(), 0);
}

#[test]
fn bounded_action_queue_dequeue_from_full_queue_returns_item() {
    let queue = BoundedActionCompletionQueue::new(2).unwrap();
    queue.enqueue(make_ticket(0)).unwrap();
    queue.enqueue(make_ticket(1)).unwrap();
    assert!(queue.is_full());

    let result = queue.dequeue();
    assert!(result.is_some());
    assert_eq!(result.unwrap().seq.get(), 0);
}

#[test]
fn bounded_action_queue_dequeue_allows_re_enqueue() {
    let queue = BoundedActionCompletionQueue::new(2).unwrap();
    queue.enqueue(make_ticket(0)).unwrap();
    queue.dequeue().unwrap();
    assert_eq!(queue.len(), 0);

    queue.enqueue(make_ticket(1)).unwrap();
    assert_eq!(queue.len(), 1);

    let result = queue.dequeue();
    assert!(result.is_some());
    assert_eq!(result.unwrap().seq.get(), 1);
}

#[test]
fn bounded_action_queue_dequeue_from_empty_returns_none() {
    let queue = BoundedActionCompletionQueue::new(4).unwrap();
    let result = queue.dequeue();
    assert_eq!(result, None);
}

#[test]
fn bounded_action_queue_is_empty_true_when_new() {
    let queue = BoundedActionCompletionQueue::new(5).unwrap();
    assert!(queue.is_empty());
}

#[test]
fn bounded_action_queue_is_empty_false_after_enqueue() {
    let queue = BoundedActionCompletionQueue::new(5).unwrap();
    queue.enqueue(make_ticket(0)).unwrap();
    assert!(!queue.is_empty());
}

#[test]
fn bounded_action_queue_is_empty_true_after_drain() {
    let queue = BoundedActionCompletionQueue::new(3).unwrap();
    queue.enqueue(make_ticket(0)).unwrap();
    queue.enqueue(make_ticket(1)).unwrap();
    assert!(queue.dequeue().is_some());
    assert!(queue.dequeue().is_some());
    assert!(queue.is_empty());
}

#[test]
fn bounded_action_queue_is_full_false_when_empty() {
    let queue = BoundedActionCompletionQueue::new(4).unwrap();
    assert!(!queue.is_full());
}

#[test]
fn bounded_action_queue_is_full_true_when_at_capacity() {
    let queue = BoundedActionCompletionQueue::new(3).unwrap();
    queue.enqueue(make_ticket(0)).unwrap();
    queue.enqueue(make_ticket(1)).unwrap();
    queue.enqueue(make_ticket(2)).unwrap();
    assert!(queue.is_full());
}

#[test]
fn bounded_action_queue_is_full_false_when_below_capacity() {
    let queue = BoundedActionCompletionQueue::new(3).unwrap();
    queue.enqueue(make_ticket(0)).unwrap();
    queue.enqueue(make_ticket(1)).unwrap();
    assert!(!queue.is_full());
}

#[test]
fn bounded_action_queue_capacity_one_is_full_after_single_enqueue() {
    let queue = BoundedActionCompletionQueue::new(1).unwrap();
    assert!(!queue.is_full());
    queue.enqueue(make_ticket(0)).unwrap();
    assert!(queue.is_full());
}

#[test]
fn bounded_action_queue_remaining_capacity_equals_capacity_when_empty() {
    let queue = BoundedActionCompletionQueue::new(16).unwrap();
    assert_eq!(queue.remaining_capacity(), 16);
}

#[test]
fn bounded_action_queue_remaining_capacity_is_zero_when_full() {
    let queue = BoundedActionCompletionQueue::new(4).unwrap();
    for i in 0..4 {
        queue.enqueue(make_ticket(i)).unwrap();
    }
    assert_eq!(queue.remaining_capacity(), 0);
}

#[test]
fn bounded_action_queue_remaining_capacity_decrements_after_enqueue() {
    let queue = BoundedActionCompletionQueue::new(8).unwrap();
    queue.enqueue(make_ticket(0)).unwrap();
    queue.enqueue(make_ticket(1)).unwrap();
    queue.enqueue(make_ticket(2)).unwrap();
    assert_eq!(queue.remaining_capacity(), 5);
}

#[test]
fn bounded_action_queue_remaining_capacity_increments_after_dequeue() {
    let queue = BoundedActionCompletionQueue::new(8).unwrap();
    queue.enqueue(make_ticket(0)).unwrap();
    queue.enqueue(make_ticket(1)).unwrap();
    queue.enqueue(make_ticket(2)).unwrap();
    assert!(queue.dequeue().is_some());
    assert_eq!(queue.remaining_capacity(), 6);
}

#[test]
fn bounded_action_queue_remaining_capacity_partial_fills_correctly() {
    let queue = BoundedActionCompletionQueue::new(10).unwrap();
    queue.enqueue(make_ticket(0)).unwrap();
    queue.enqueue(make_ticket(1)).unwrap();
    queue.enqueue(make_ticket(2)).unwrap();
    assert_eq!(queue.remaining_capacity(), 7);
}

#[test]
fn bounded_action_queue_remaining_capacity_after_drain_equals_capacity() {
    let queue = BoundedActionCompletionQueue::new(5).unwrap();
    queue.enqueue(make_ticket(0)).unwrap();
    queue.enqueue(make_ticket(1)).unwrap();
    assert!(queue.dequeue().is_some());
    assert!(queue.dequeue().is_some());
    assert_eq!(queue.remaining_capacity(), 5);
}

#[test]
fn bounded_action_queue_emits_backpressure_warning_at_80_percent_capacity() {
    let (queue, rx) = BoundedActionCompletionQueue::with_backpressure(10).unwrap();
    for i in 0..7 {
        queue.enqueue(make_ticket(i)).unwrap();
    }
    queue.enqueue(make_ticket(7)).unwrap();
    let warning = rx.recv_timeout(std::time::Duration::from_millis(100));
    assert!(warning.is_ok());
    let w = warning.unwrap();
    assert_eq!(w.depth, 8);
    assert_eq!(w.capacity, 10);
}

#[test]
fn bounded_action_queue_emits_backpressure_warning_just_above_80_percent() {
    let (queue, rx) = BoundedActionCompletionQueue::with_backpressure(10).unwrap();
    for i in 0..8 {
        queue.enqueue(make_ticket(i)).unwrap();
    }
    let drained_warning = rx.try_recv();
    assert!(drained_warning.is_ok());
    queue.enqueue(make_ticket(8)).unwrap();
    let warning = rx.recv_timeout(std::time::Duration::from_millis(100));
    assert!(warning.is_ok());
    let w = warning.unwrap();
    assert_eq!(w.depth, 9);
    assert_eq!(w.capacity, 10);
}

#[test]
fn bounded_action_queue_does_not_emit_warning_below_80_percent() {
    let (queue, rx) = BoundedActionCompletionQueue::with_backpressure(10).unwrap();
    for i in 0..7 {
        queue.enqueue(make_ticket(i)).unwrap();
    }
    queue.enqueue(make_ticket(7)).unwrap();
    let threshold_warning = rx.try_recv();
    assert!(threshold_warning.is_ok());
    let (queue2, rx2) = BoundedActionCompletionQueue::with_backpressure(10).unwrap();
    for i in 0..7 {
        queue2.enqueue(make_ticket(i)).unwrap();
    }
    let result2 = rx2.try_recv();
    assert_eq!(result2, Err(std::sync::mpsc::TryRecvError::Empty));
}

#[test]
fn bounded_action_queue_backpressure_warning_contains_depth_and_capacity() {
    let (queue, rx) = BoundedActionCompletionQueue::with_backpressure(5).unwrap();
    for i in 0..4 {
        queue.enqueue(make_ticket(i)).unwrap();
    }
    queue.enqueue(make_ticket(4)).unwrap();
    let warning = rx.recv_timeout(std::time::Duration::from_millis(100));
    assert!(warning.is_ok());
    let w = warning.unwrap();
    assert_eq!(w.depth, 4);
    assert_eq!(w.capacity, 5);
}

#[test]
fn bounded_action_queue_no_backpressure_when_empty() {
    let (_queue, rx) = BoundedActionCompletionQueue::with_backpressure(10).unwrap();
    let result = rx.try_recv();
    assert_eq!(result, Err(std::sync::mpsc::TryRecvError::Empty));
}

#[test]
fn bounded_action_queue_backpressure_threshold_is_exclusive() {
    let (queue, rx) = BoundedActionCompletionQueue::with_backpressure(5).unwrap();
    for i in 0..3 {
        queue.enqueue(make_ticket(i)).unwrap();
    }
    let warning_before_threshold = rx.try_recv();
    assert_eq!(
        warning_before_threshold,
        Err(std::sync::mpsc::TryRecvError::Empty)
    );

    queue.enqueue(make_ticket(3)).unwrap();
    let warning = rx.recv_timeout(std::time::Duration::from_millis(100));
    assert!(warning.is_ok());
}

#[test]
fn bounded_action_queue_len_is_zero_after_draining_all_items() {
    let queue = BoundedActionCompletionQueue::new(5).unwrap();
    for i in 0..5 {
        queue.enqueue(make_ticket(i)).unwrap();
    }
    assert!(queue.dequeue().is_some());
    assert!(queue.dequeue().is_some());
    assert!(queue.dequeue().is_some());
    assert!(queue.dequeue().is_some());
    assert!(queue.dequeue().is_some());
    assert_eq!(queue.len(), 0);
    assert!(queue.is_empty());
    assert_eq!(queue.remaining_capacity(), 5);
}

#[test]
fn bounded_action_queue_dequeue_returns_none_after_empty() {
    let queue = BoundedActionCompletionQueue::new(3).unwrap();
    queue.enqueue(make_ticket(0)).unwrap();
    assert!(queue.dequeue().is_some());
    let result = queue.dequeue();
    assert_eq!(result, None);
}

#[test]
fn bounded_action_queue_multiple_enqueue_dequeue_cycles() {
    let queue = BoundedActionCompletionQueue::new(3).unwrap();

    queue.enqueue(make_ticket(0)).unwrap();
    queue.enqueue(make_ticket(1)).unwrap();
    assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(0));
    assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(1));

    queue.enqueue(make_ticket(2)).unwrap();
    queue.enqueue(make_ticket(3)).unwrap();
    assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(2));
    assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(3));

    assert!(queue.is_empty());
}

#[test]
fn bounded_action_queue_remaining_capacity_equals_capacity_after_drain() {
    let queue = BoundedActionCompletionQueue::new(5).unwrap();
    for i in 0..5 {
        queue.enqueue(make_ticket(i)).unwrap();
    }
    while queue.dequeue().is_some() {}
    assert_eq!(queue.remaining_capacity(), 5);
}

#[test]
fn bounded_action_queue_capacity_one_enqueue_first_succeeds() {
    let queue = BoundedActionCompletionQueue::new(1).unwrap();
    let result = queue.enqueue(make_ticket(0));
    assert_eq!(result, Ok(()));
    assert_eq!(queue.len(), 1);
    assert!(queue.is_full());
}

#[test]
fn bounded_action_queue_capacity_one_enqueue_second_fails() {
    let queue = BoundedActionCompletionQueue::new(1).unwrap();
    queue.enqueue(make_ticket(0)).unwrap();
    let result = queue.enqueue(make_ticket(1));
    assert_eq!(
        result,
        Err(ActionQueueError::QueueFull {
            capacity: ActionQueueCapacity::new_unchecked(1)
        })
    );
}

#[test]
fn bounded_action_queue_capacity_one_dequeue_returns_item() {
    let queue = BoundedActionCompletionQueue::new(1).unwrap();
    queue.enqueue(make_ticket(42)).unwrap();
    let result = queue.dequeue();
    assert!(result.is_some());
    assert_eq!(result.unwrap().seq.get(), 42);
}

#[test]
fn bounded_action_queue_capacity_one_dequeue_then_requeue() {
    let queue = BoundedActionCompletionQueue::new(1).unwrap();
    queue.enqueue(make_ticket(0)).unwrap();
    queue.dequeue().unwrap();
    assert!(queue.is_empty());
    assert!(!queue.is_full());

    queue.enqueue(make_ticket(1)).unwrap();
    assert!(queue.is_full());
    assert_eq!(queue.len(), 1);
}

#[test]
fn bounded_action_queue_large_capacity_tracks_correctly() {
    let queue = BoundedActionCompletionQueue::new(1000).unwrap();
    assert_eq!(queue.capacity(), 1000);
    assert_eq!(queue.remaining_capacity(), 1000);

    for i in 0..500 {
        queue.enqueue(make_ticket(i)).unwrap();
    }
    assert_eq!(queue.len(), 500);
    assert_eq!(queue.remaining_capacity(), 500);
}

#[test]
fn bounded_action_queue_large_capacity_backpressure_fires_at_80_percent() {
    let (queue, rx) = BoundedActionCompletionQueue::with_backpressure(100).unwrap();
    for i in 0..79 {
        queue.enqueue(make_ticket(i)).unwrap();
    }
    let warning_before_threshold = rx.try_recv();
    assert_eq!(
        warning_before_threshold,
        Err(std::sync::mpsc::TryRecvError::Empty)
    );

    queue.enqueue(make_ticket(79)).unwrap();
    let warning = rx.recv_timeout(std::time::Duration::from_millis(100));
    assert!(warning.is_ok());
}

#[test]
fn bounded_action_queue_invariant_len_plus_remaining_equals_capacity_new() {
    let queue = BoundedActionCompletionQueue::new(7).unwrap();
    assert_eq!(queue.len() + queue.remaining_capacity(), 7);
}

#[test]
fn bounded_action_queue_invariant_len_plus_remaining_equals_capacity_after_enqueue() {
    let queue = BoundedActionCompletionQueue::new(7).unwrap();
    queue.enqueue(make_ticket(0)).unwrap();
    assert_eq!(queue.len() + queue.remaining_capacity(), 7);
    queue.enqueue(make_ticket(1)).unwrap();
    assert_eq!(queue.len() + queue.remaining_capacity(), 7);
}

#[test]
fn bounded_action_queue_invariant_len_plus_remaining_equals_capacity_after_dequeue() {
    let queue = BoundedActionCompletionQueue::new(7).unwrap();
    queue.enqueue(make_ticket(0)).unwrap();
    queue.enqueue(make_ticket(1)).unwrap();
    assert!(queue.dequeue().is_some());
    assert_eq!(queue.len() + queue.remaining_capacity(), 7);
}

#[test]
fn bounded_action_queue_invariant_len_plus_remaining_equals_capacity_full() {
    let queue = BoundedActionCompletionQueue::new(7).unwrap();
    for i in 0..7 {
        queue.enqueue(make_ticket(i)).unwrap();
    }
    assert_eq!(queue.len() + queue.remaining_capacity(), 7);
}

#[test]
fn bounded_action_queue_invariant_len_plus_remaining_equals_capacity_after_drain() {
    let queue = BoundedActionCompletionQueue::new(7).unwrap();
    for i in 0..7 {
        queue.enqueue(make_ticket(i)).unwrap();
    }
    while queue.dequeue().is_some() {}
    assert_eq!(queue.len() + queue.remaining_capacity(), 7);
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
fn bounded_action_queue_enqueue_dequeue_roundtrip_single_item() {
    let queue = BoundedActionCompletionQueue::new(5).unwrap();
    let ticket = make_ticket(123);
    queue.enqueue(ticket).unwrap();

    let dequeued = queue.dequeue();
    assert!(dequeued.is_some());
    assert_eq!(dequeued.unwrap().seq.get(), 123);
}

#[test]
fn bounded_action_queue_enqueue_dequeue_roundtrip_multiple_items() {
    let queue = BoundedActionCompletionQueue::new(5).unwrap();
    for i in 0..5 {
        queue.enqueue(make_ticket(i)).unwrap();
    }

    for i in 0..5 {
        let dequeued = queue.dequeue();
        assert!(dequeued.is_some());
        assert_eq!(dequeued.unwrap().seq.get(), i as u64);
    }

    assert!(queue.is_empty());
}

#[test]
fn bounded_action_queue_enqueue_dequeue_preserves_all_tickets() {
    let queue = BoundedActionCompletionQueue::new(10).unwrap();
    let tickets: Vec<_> = (0..10).map(make_ticket).collect();

    for t in &tickets {
        queue.enqueue(t.clone()).unwrap();
    }

    let mut dequeued = Vec::new();
    while let Some(t) = queue.dequeue() {
        dequeued.push(t);
    }

    assert_eq!(dequeued.len(), 10);
    for (original, roundtrip) in tickets.iter().zip(dequeued.iter()) {
        assert_eq!(original.seq, roundtrip.seq);
        assert_eq!(original.action, roundtrip.action);
    }
}

#[test]
fn bounded_action_queue_many_items_at_capacity() {
    let queue = BoundedActionCompletionQueue::new(100).unwrap();
    for i in 0..100 {
        queue.enqueue(make_ticket(i)).unwrap();
    }
    assert!(queue.is_full());
    assert_eq!(queue.len(), 100);
    assert_eq!(queue.remaining_capacity(), 0);

    let result = queue.enqueue(make_ticket(999));
    assert_eq!(
        result,
        Err(ActionQueueError::QueueFull {
            capacity: ActionQueueCapacity::new_unchecked(100)
        })
    );
}

#[test]
fn bounded_action_queue_interleaved_enqueue_dequeue() {
    let queue = BoundedActionCompletionQueue::new(5).unwrap();

    queue.enqueue(make_ticket(0)).unwrap();
    queue.enqueue(make_ticket(1)).unwrap();
    assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(0));

    queue.enqueue(make_ticket(2)).unwrap();
    queue.enqueue(make_ticket(3)).unwrap();
    assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(1));
    assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(2));

    queue.enqueue(make_ticket(4)).unwrap();
    queue.enqueue(make_ticket(5)).unwrap();
    assert_eq!(queue.dequeue().map(|t| t.seq.get()), Some(3));

    queue.enqueue(make_ticket(6)).unwrap();
    queue.enqueue(make_ticket(7)).unwrap();
    queue.enqueue(make_ticket(8)).unwrap();
    assert!(queue.is_full());
    queue.enqueue(make_ticket(9)).unwrap_err();
}
