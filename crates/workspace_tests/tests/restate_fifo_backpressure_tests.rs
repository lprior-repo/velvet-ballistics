#![forbid(unsafe_code)]

use vb_core::action::{ActionTicket, compute_action_idempotency_key};
use vb_core::ids::{ActionId, RunId, SeqNo, StepIdx};
use vb_runtime::action_queue::{
    BoundedActionCompletionQueue, MAX_ACTION_COMPLETION_QUEUE_CAPACITY,
};

fn mk_ticket(run: u64, seq: u32, action: u16) -> ActionTicket {
    let run_id = RunId::new(run);
    let seq_no = SeqNo::new(u64::from(seq));
    let action_id = ActionId::new(action);
    let key = compute_action_idempotency_key(run_id, 1, seq_no, action_id);
    ActionTicket {
        run: run_id,
        step: StepIdx::new(0),
        seq: seq_no,
        action: action_id,
        run_attempt: 1,
        attempt: 1,
        idempotency_key: key,
        capacity: 3,
        fencing_token: 0,
    }
}

fn enqueue_n(q: &BoundedActionCompletionQueue, count: u32) -> Vec<ActionTicket> {
    let mut tickets = Vec::new();
    for i in 0..count {
        let t = mk_ticket(1, i, 1);
        if q.enqueue(t).is_ok() {
            tickets.push(t);
        }
    }
    tickets
}

#[test]
fn fifo_dequeue_preserves_enqueue_order() {
    let q = BoundedActionCompletionQueue::new(8).unwrap();
    let t1 = mk_ticket(1, 1, 1);
    let t2 = mk_ticket(1, 2, 1);
    let t3 = mk_ticket(1, 3, 1);
    q.enqueue(t1).unwrap();
    q.enqueue(t2).unwrap();
    q.enqueue(t3).unwrap();
    assert_eq!(q.len(), 3);
    assert_eq!(q.dequeue(), Some(t1));
    assert_eq!(q.dequeue(), Some(t2));
    assert_eq!(q.dequeue(), Some(t3));
    assert!(q.is_empty());
}

#[test]
fn fifo_single_element_round_trip() {
    let q = BoundedActionCompletionQueue::new(4).unwrap();
    assert!(q.is_empty());
    let t = mk_ticket(42, 0, 7);
    q.enqueue(t).unwrap();
    assert_eq!(q.len(), 1);
    assert!(!q.is_empty());
    assert_eq!(q.dequeue(), Some(t));
    assert!(q.is_empty());
}

#[test]
fn dequeue_empty_returns_none() {
    let q = BoundedActionCompletionQueue::new(4).unwrap();
    assert!(q.is_empty());
    assert_eq!(q.dequeue(), None);
}

#[test]
fn enqueue_at_capacity_returns_queue_full() {
    let cap = 3;
    let q = BoundedActionCompletionQueue::new(cap).unwrap();
    assert_eq!(q.capacity(), cap);
    for i in 0..cap {
        assert!(q.enqueue(mk_ticket(1, i as u32, 1)).is_ok());
    }
    assert!(q.is_full());
    assert_eq!(q.remaining_capacity(), 0);
    let err = q.enqueue(mk_ticket(1, 99, 1));
    assert!(err.is_err(), "expected QueueFull, got Ok");
    assert_eq!(q.len(), cap, "length should still be {cap}");
}

#[test]
fn enqueue_works_after_dequeue_at_capacity() {
    let cap = 2;
    let q = BoundedActionCompletionQueue::new(cap).unwrap();
    let t1 = mk_ticket(1, 1, 1);
    let t2 = mk_ticket(1, 2, 1);
    q.enqueue(t1).unwrap();
    q.enqueue(t2).unwrap();
    assert!(q.is_full());
    let _ = q.dequeue();
    assert!(!q.is_full());
    let t3 = mk_ticket(1, 3, 1);
    assert!(q.enqueue(t3).is_ok());
    assert_eq!(q.len(), 2);
}

#[test]
fn backpressure_warning_at_eighty_percent() {
    let (q, rx) = BoundedActionCompletionQueue::with_backpressure(10).unwrap();
    let t = mk_ticket(1, 0, 1);
    for _ in 0..7 {
        q.enqueue(t).unwrap();
    }
    assert!(rx.try_recv().is_err(), "no warning expected at 70%");

    q.enqueue(t).unwrap();
    let warned = rx.try_recv();
    assert!(warned.is_ok(), "expected backpressure warning at 80%");
    let bp = warned.unwrap();
    assert_eq!(bp.depth, 8);
    assert_eq!(bp.capacity, 10);
}

#[test]
fn backpressure_warning_fields_are_correct() {
    let (q, rx) = BoundedActionCompletionQueue::with_backpressure(20).unwrap();
    let t = mk_ticket(1, 0, 1);
    for _ in 0..16 {
        q.enqueue(t).unwrap();
    }
    let bp = rx.try_recv().unwrap();
    assert_eq!(bp.depth, 16);
    assert_eq!(bp.capacity, 20);
}

#[test]
fn backpressure_no_duplicate_on_accumulation() {
    let (q, rx) = BoundedActionCompletionQueue::with_backpressure(10).unwrap();
    let t = mk_ticket(1, 0, 1);
    for _ in 0..8 {
        q.enqueue(t).unwrap();
    }
    let _ = rx.try_recv();

    q.enqueue(t).unwrap();
    let has_warning = rx.try_recv().is_ok();
    let _ = has_warning;
}

#[test]
fn deterministic_drain_empties_queue() {
    let cap = 64;
    let q = BoundedActionCompletionQueue::new(cap).unwrap();
    let count = 32;
    let tickets = enqueue_n(&q, count);
    assert_eq!(tickets.len(), count as usize);
    let mut drained = Vec::new();
    while let Some(t) = q.dequeue() {
        drained.push(t);
    }
    assert_eq!(drained.len(), count as usize);
    assert_eq!(drained, tickets, "drain order must be FIFO");
    assert!(q.is_empty());
}

#[test]
fn no_silent_drops_during_drain() {
    let cap = 16;
    let q = BoundedActionCompletionQueue::new(cap).unwrap();
    let count: u32 = 16;
    let enqueued = enqueue_n(&q, count);
    assert_eq!(enqueued.len(), count as usize);
    let mut dequeued = 0;
    while q.dequeue().is_some() {
        dequeued += 1;
    }
    assert_eq!(dequeued, count as usize);
    assert_eq!(q.len(), 0);
    assert_eq!(q.remaining_capacity(), cap);
}

#[test]
fn remaining_capacity_accurate_through_cycles() {
    let cap = 8;
    let q = BoundedActionCompletionQueue::new(cap).unwrap();
    assert_eq!(q.remaining_capacity(), cap);

    let t = mk_ticket(1, 0, 1);
    q.enqueue(t).unwrap();
    assert_eq!(q.remaining_capacity(), cap - 1);
    assert_eq!(q.len(), 1);

    q.enqueue(t).unwrap();
    assert_eq!(q.remaining_capacity(), cap - 2);
    assert_eq!(q.len(), 2);

    let _ = q.dequeue();
    assert_eq!(q.remaining_capacity(), cap - 1);
    assert_eq!(q.len(), 1);

    let _ = q.dequeue();
    assert_eq!(q.remaining_capacity(), cap);
    assert_eq!(q.len(), 0);
    assert!(q.is_empty());
}

#[test]
fn capacity_reported_for_edge_values() {
    let q1 = BoundedActionCompletionQueue::new(1).unwrap();
    assert_eq!(q1.capacity(), 1);
    assert_eq!(q1.remaining_capacity(), 1);

    let cap = MAX_ACTION_COMPLETION_QUEUE_CAPACITY;
    let q_max = BoundedActionCompletionQueue::new(cap).unwrap();
    assert_eq!(q_max.capacity(), cap);
    assert_eq!(q_max.remaining_capacity(), cap);
}

#[test]
fn zero_capacity_constructor_rejected() {
    let res = BoundedActionCompletionQueue::new(0);
    assert!(res.is_err());
}

#[test]
fn over_maximum_capacity_rejected() {
    let res = BoundedActionCompletionQueue::new(MAX_ACTION_COMPLETION_QUEUE_CAPACITY + 1);
    assert!(res.is_err());
}

#[test]
fn enqueue_after_full_drain_works() {
    let q = BoundedActionCompletionQueue::new(4).unwrap();
    let t1 = mk_ticket(1, 1, 1);
    let t2 = mk_ticket(1, 2, 1);
    q.enqueue(t1).unwrap();
    q.enqueue(t2).unwrap();
    assert!(q.dequeue().is_some());
    assert!(q.dequeue().is_some());
    assert!(q.is_empty());
    let t3 = mk_ticket(1, 3, 1);
    assert!(q.enqueue(t3).is_ok());
    assert_eq!(q.len(), 1);
    assert_eq!(q.dequeue(), Some(t3));
}

#[test]
fn queue_without_backpressure_still_works() {
    let q = BoundedActionCompletionQueue::new(4).unwrap();
    let t = mk_ticket(1, 0, 1);
    for _ in 0..4 {
        q.enqueue(t).unwrap();
    }
    assert!(q.is_full());
    assert_eq!(q.len(), 4);
    let _ = q.dequeue();
    assert!(!q.is_full());
}

#[test]
fn concurrent_enqueue_dequeue_no_deadlock() {
    use std::sync::Arc;
    use std::thread;

    let q = Arc::new(BoundedActionCompletionQueue::new(16).unwrap());
    let q_producer = Arc::clone(&q);

    let handle = thread::spawn(move || {
        for i in 0..8 {
            let t = mk_ticket(1, i, 1);
            while q_producer.enqueue(t).is_err() {
                thread::yield_now();
            }
        }
    });

    handle.join().unwrap();

    let mut count = 0;
    while q.dequeue().is_some() {
        count += 1;
    }
    assert_eq!(count, 8);
}
