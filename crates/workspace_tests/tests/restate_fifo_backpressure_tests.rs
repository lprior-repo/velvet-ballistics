#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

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

fn enqueue_n(
    q: &BoundedActionCompletionQueue,
    count: u32,
) -> std::result::Result<Vec<ActionTicket>, Box<dyn std::error::Error>> {
    let mut tickets = Vec::new();
    for i in 0..count {
        let t = mk_ticket(1, i, 1);
        if q.enqueue(t).is_ok() {
            tickets.push(t);
        }
    }
    Ok(tickets)
}

#[test]
fn fifo_dequeue_preserves_enqueue_order() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let q = BoundedActionCompletionQueue::new(8)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    let t1 = mk_ticket(1, 1, 1);
    let t2 = mk_ticket(1, 2, 1);
    let t3 = mk_ticket(1, 3, 1);
    q.enqueue(t1)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    q.enqueue(t2)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    q.enqueue(t3)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    try_assert_eq!(q.len(), 3)?;
    try_assert_eq!(q.dequeue(), Some(t1))?;
    try_assert_eq!(q.dequeue(), Some(t2))?;
    try_assert_eq!(q.dequeue(), Some(t3))?;
    ensure!(q.is_empty())?;

    Ok(())
}

#[test]
fn fifo_single_element_round_trip() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let q = BoundedActionCompletionQueue::new(4)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    ensure!(q.is_empty())?;
    let t = mk_ticket(42, 0, 7);
    q.enqueue(t)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    try_assert_eq!(q.len(), 1)?;
    ensure!(!q.is_empty())?;
    try_assert_eq!(q.dequeue(), Some(t))?;
    ensure!(q.is_empty())?;

    Ok(())
}

#[test]
fn dequeue_empty_returns_none() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let q = BoundedActionCompletionQueue::new(4)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    ensure!(q.is_empty())?;
    try_assert_eq!(q.dequeue(), None)?;

    Ok(())
}

#[test]
fn enqueue_at_capacity_returns_queue_full() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let cap = 3;
    let q = BoundedActionCompletionQueue::new(cap)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    try_assert_eq!(q.capacity(), cap)?;
    for i in 0..cap {
        ensure!(q.enqueue(mk_ticket(1, u32::try_from(i)?, 1)).is_ok())?;
    }
    ensure!(q.is_full())?;
    try_assert_eq!(q.remaining_capacity(), 0)?;
    let err = q.enqueue(mk_ticket(1, 99, 1));
    ensure!(err.is_err(), "expected QueueFull, got Ok")?;
    try_assert_eq!(q.len(), cap, "length should still be {cap}")?;

    Ok(())
}

#[test]
fn enqueue_works_after_dequeue_at_capacity() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    let cap = 2;
    let q = BoundedActionCompletionQueue::new(cap)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    let t1 = mk_ticket(1, 1, 1);
    let t2 = mk_ticket(1, 2, 1);
    q.enqueue(t1)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    q.enqueue(t2)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    ensure!(q.is_full())?;
    q.dequeue().ok_or("queued ticket")?;
    ensure!(!q.is_full())?;
    let t3 = mk_ticket(1, 3, 1);
    ensure!(q.enqueue(t3).is_ok())?;
    try_assert_eq!(q.len(), 2)?;

    Ok(())
}

#[test]
fn backpressure_warning_at_eighty_percent() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let (q, rx) = BoundedActionCompletionQueue::with_backpressure(10)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    let t = mk_ticket(1, 0, 1);
    for _ in 0..7 {
        q.enqueue(t)
            .map_err(|error| format!("fixture operation: {error:?}"))?;
    }
    ensure!(rx.try_recv().is_err(), "no warning expected at 70%")?;

    q.enqueue(t)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    let warned = rx.try_recv();
    ensure!(warned.is_ok(), "expected backpressure warning at 80%")?;
    let bp = warned.map_err(|error| format!("fixture operation: {error:?}"))?;
    try_assert_eq!(bp.depth, 8)?;
    try_assert_eq!(bp.capacity, 10)?;

    Ok(())
}

#[test]
fn backpressure_warning_fields_are_correct() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    let (q, rx) = BoundedActionCompletionQueue::with_backpressure(20)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    let t = mk_ticket(1, 0, 1);
    for _ in 0..16 {
        q.enqueue(t)
            .map_err(|error| format!("fixture operation: {error:?}"))?;
    }
    let bp = rx
        .try_recv()
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    try_assert_eq!(bp.depth, 16)?;
    try_assert_eq!(bp.capacity, 20)?;

    Ok(())
}

#[test]
fn backpressure_no_duplicate_on_accumulation() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    let (q, rx) = BoundedActionCompletionQueue::with_backpressure(10)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    let t = mk_ticket(1, 0, 1);
    for depth in 1..=9 {
        q.enqueue(t)
            .map_err(|error| format!("fixture operation: {error:?}"))?;
        if depth >= 8 {
            let warning = rx.try_recv()?;
            try_assert_eq!((warning.depth, warning.capacity), (depth, 10))?;
        }
        try_assert_eq!(
            rx.try_recv().err(),
            Some(std::sync::mpsc::TryRecvError::Empty),
            "unexpected extra warning or disconnected channel at depth {depth}"
        )?;
    }

    Ok(())
}

#[test]
fn deterministic_drain_empties_queue() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let cap = 64;
    let q = BoundedActionCompletionQueue::new(cap)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    let count = 32;
    let tickets = enqueue_n(&q, count)?;
    try_assert_eq!(tickets.len(), usize::try_from(count)?)?;
    let mut drained = Vec::new();
    while let Some(t) = q.dequeue() {
        drained.push(t);
    }
    try_assert_eq!(drained.len(), usize::try_from(count)?)?;
    try_assert_eq!(drained, tickets, "drain order must be FIFO")?;
    ensure!(q.is_empty())?;

    Ok(())
}

#[test]
fn no_silent_drops_during_drain() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let cap = 16;
    let q = BoundedActionCompletionQueue::new(cap)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    let count: u32 = 16;
    let enqueued = enqueue_n(&q, count)?;
    try_assert_eq!(enqueued.len(), usize::try_from(count)?)?;
    let mut dequeued = 0;
    while q.dequeue().is_some() {
        dequeued += 1;
    }
    try_assert_eq!(dequeued, usize::try_from(count)?)?;
    try_assert_eq!(q.len(), 0)?;
    try_assert_eq!(q.remaining_capacity(), cap)?;

    Ok(())
}

#[test]
fn remaining_capacity_accurate_through_cycles()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let cap = 8;
    let q = BoundedActionCompletionQueue::new(cap)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    try_assert_eq!(q.remaining_capacity(), cap)?;

    let t = mk_ticket(1, 0, 1);
    q.enqueue(t)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    try_assert_eq!(q.remaining_capacity(), cap - 1)?;
    try_assert_eq!(q.len(), 1)?;

    q.enqueue(t)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    try_assert_eq!(q.remaining_capacity(), cap - 2)?;
    try_assert_eq!(q.len(), 2)?;

    q.dequeue().ok_or("queued ticket")?;
    try_assert_eq!(q.remaining_capacity(), cap - 1)?;
    try_assert_eq!(q.len(), 1)?;

    q.dequeue().ok_or("queued ticket")?;
    try_assert_eq!(q.remaining_capacity(), cap)?;
    try_assert_eq!(q.len(), 0)?;
    ensure!(q.is_empty())?;

    Ok(())
}

#[test]
fn capacity_reported_for_edge_values() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let q1 = BoundedActionCompletionQueue::new(1)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    try_assert_eq!(q1.capacity(), 1)?;
    try_assert_eq!(q1.remaining_capacity(), 1)?;

    let cap = MAX_ACTION_COMPLETION_QUEUE_CAPACITY;
    let q_max = BoundedActionCompletionQueue::new(cap)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    try_assert_eq!(q_max.capacity(), cap)?;
    try_assert_eq!(q_max.remaining_capacity(), cap)?;

    Ok(())
}

#[test]
fn zero_capacity_constructor_rejected() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let res = BoundedActionCompletionQueue::new(0);
    ensure!(res.is_err())?;

    Ok(())
}

#[test]
fn over_maximum_capacity_rejected() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let res = BoundedActionCompletionQueue::new(MAX_ACTION_COMPLETION_QUEUE_CAPACITY + 1);
    ensure!(res.is_err())?;

    Ok(())
}

#[test]
fn enqueue_after_full_drain_works() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let q = BoundedActionCompletionQueue::new(4)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    let t1 = mk_ticket(1, 1, 1);
    let t2 = mk_ticket(1, 2, 1);
    q.enqueue(t1)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    q.enqueue(t2)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    ensure!(q.dequeue().is_some())?;
    ensure!(q.dequeue().is_some())?;
    ensure!(q.is_empty())?;
    let t3 = mk_ticket(1, 3, 1);
    ensure!(q.enqueue(t3).is_ok())?;
    try_assert_eq!(q.len(), 1)?;
    try_assert_eq!(q.dequeue(), Some(t3))?;

    Ok(())
}

#[test]
fn queue_without_backpressure_still_works() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let q = BoundedActionCompletionQueue::new(4)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    let t = mk_ticket(1, 0, 1);
    for _ in 0..4 {
        q.enqueue(t)
            .map_err(|error| format!("fixture operation: {error:?}"))?;
    }
    ensure!(q.is_full())?;
    try_assert_eq!(q.len(), 4)?;
    q.dequeue().ok_or("queued ticket")?;
    ensure!(!q.is_full())?;

    Ok(())
}

#[test]
fn concurrent_enqueue_dequeue_no_deadlock() -> std::result::Result<(), Box<dyn std::error::Error>> {
    use std::sync::Arc;
    use std::thread;

    let q = Arc::new(
        BoundedActionCompletionQueue::new(16)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    );
    let q_producer = Arc::clone(&q);

    let handle = thread::spawn(move || {
        for i in 0..8 {
            let t = mk_ticket(1, i, 1);
            while q_producer.enqueue(t).is_err() {
                thread::yield_now();
            }
        }
    });

    handle
        .join()
        .map_err(|error| format!("fixture operation: {error:?}"))?;

    let mut count = 0;
    while q.dequeue().is_some() {
        count += 1;
    }
    try_assert_eq!(count, 8)?;

    Ok(())
}
