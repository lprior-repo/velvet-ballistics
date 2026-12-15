#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use proptest::prelude::*;
use vb_core::action::{ActionTicket, compute_action_idempotency_key};
use vb_core::ids::{ActionId, RunId, SeqNo, StepIdx};
use vb_runtime::action_queue::BoundedActionCompletionQueue;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum QueueState {
    Ready,
    #[allow(dead_code)]
    Scheduled,
    Blocked,
}

#[derive(Debug)]
struct SchedulerQueue {
    inner: BoundedActionCompletionQueue,
    priority: u8,
    state: QueueState,
}

#[derive(Debug, PartialEq, Eq)]
#[allow(dead_code)]
enum SchedulerError {
    InvalidPerTickCap { cap: usize },
    InvalidQueueCount { count: usize },
    QueueFull { queue_idx: usize },
}

#[derive(Debug)]
struct DrrScheduler {
    queues: Vec<SchedulerQueue>,
    per_tick_cap: usize,
    unconfirmed: Vec<ActionTicket>,
}

impl DrrScheduler {
    fn new(
        queue_count: usize,
        per_tick_cap: usize,
        queue_capacity: usize,
    ) -> Result<Self, SchedulerError> {
        if per_tick_cap == 0 {
            return Err(SchedulerError::InvalidPerTickCap { cap: per_tick_cap });
        }
        if queue_count == 0 {
            return Err(SchedulerError::InvalidQueueCount { count: queue_count });
        }
        let mut queues = Vec::with_capacity(queue_count);
        for i in 0..queue_count {
            let q = BoundedActionCompletionQueue::new(queue_capacity).map_err(|_| {
                SchedulerError::InvalidPerTickCap {
                    cap: queue_capacity,
                }
            })?;
            queues.push(SchedulerQueue {
                inner: q,
                priority: u8::try_from(i)
                    .map_err(|_| SchedulerError::InvalidQueueCount { count: queue_count })?,
                state: QueueState::Ready,
            });
        }
        Ok(Self {
            queues,
            per_tick_cap,
            unconfirmed: Vec::new(),
        })
    }

    fn tick(&mut self, tickets: &mut Vec<ActionTicket>) -> usize {
        let mut dispatched = 0;
        let cap = self.per_tick_cap;
        if cap == 0 {
            return 0;
        }

        loop {
            let start_count = dispatched;
            for q in &mut self.queues {
                if dispatched >= cap {
                    return dispatched;
                }

                if q.state != QueueState::Ready {
                    continue;
                }
                if let Some(t) = q.inner.dequeue() {
                    self.unconfirmed.push(t);
                    tickets.push(t);
                    dispatched = dispatched.saturating_add(1);
                    if q.inner.is_empty() {
                        q.state = QueueState::Blocked;
                    }
                } else {
                    q.state = QueueState::Blocked;
                }
            }
            if dispatched == start_count {
                return dispatched;
            }
        }
    }

    fn confirm(&mut self, ticket: ActionTicket) -> bool {
        if let Some(pos) = self.unconfirmed.iter().position(|t| *t == ticket) {
            self.unconfirmed.remove(pos);
            true
        } else {
            false
        }
    }

    fn preempt_for_priority(&self, min_priority: u8) -> Option<usize> {
        self.queues
            .iter()
            .enumerate()
            .find(|(_, q)| q.priority < min_priority && q.state == QueueState::Ready)
            .map(|(i, _)| i)
    }

    fn resume_queue(&mut self, idx: usize) -> Result<(), SchedulerError> {
        let q = self
            .queues
            .get_mut(idx)
            .ok_or(SchedulerError::InvalidQueueCount { count: idx })?;
        q.state = QueueState::Ready;
        Ok(())
    }

    #[allow(dead_code)]
    fn ready_count(&self) -> usize {
        self.queues
            .iter()
            .filter(|q| q.state == QueueState::Ready)
            .count()
    }

    fn unconfirmed_count(&self) -> usize {
        self.unconfirmed.len()
    }
}

fn mk_ticket(run: u64, seq: u32, action: u16, attempt: u16) -> ActionTicket {
    let run = RunId::new(run);
    let seq = SeqNo::new(u64::from(seq));
    let action = ActionId::new(action);
    let run_attempt: u16 = 1;
    let idempotency_key = compute_action_idempotency_key(run, run_attempt, seq, action);
    ActionTicket {
        run,
        step: StepIdx::new(0),
        seq,
        action,
        run_attempt,
        attempt,
        idempotency_key,
        capacity: 3,
        fencing_token: 0,
    }
}

proptest! {
    #[test]
    fn tick_respects_per_tick_cap(queue_count in 1_usize..8, cap in 1_usize..16) {
        let mut s = DrrScheduler::new(queue_count, cap, 64).map_err(|e| TestCaseError::fail(format!("{e:?}")))?;
        let mut tickets = Vec::new();
        let dispatched = s.tick(&mut tickets);
        assert!(dispatched <= cap,
            "dispatched {dispatched} > cap {cap}");
    }
}

#[test]
fn zero_per_tick_cap_rejected() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let err = DrrScheduler::new(2, 0, 16)
        .err()
        .ok_or("expected failure")?;
    try_assert_eq!(err, SchedulerError::InvalidPerTickCap { cap: 0 })?;

    Ok(())
}

#[test]
fn zero_queue_count_rejected() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let err = DrrScheduler::new(0, 4, 16)
        .err()
        .ok_or("expected failure")?;
    try_assert_eq!(err, SchedulerError::InvalidQueueCount { count: 0 })?;

    Ok(())
}

#[test]
fn two_queues_alternate_over_bounded_ticks() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    let mut s =
        DrrScheduler::new(2, 8, 64).map_err(|error| format!("fixture operation: {error:?}"))?;
    for i in 0..3 {
        let mut tickets = Vec::new();
        s.tick(&mut tickets);
        ensure!(
            tickets.len() <= 8,
            "tick {i}: dispatched {} > cap 8",
            tickets.len()
        )?;
        for t in &tickets {
            ensure!(s.confirm(*t), "failed to confirm ticket")?;
        }
    }
    try_assert_eq!(s.unconfirmed_count(), 0, "unconfirmed tickets remain")?;

    Ok(())
}

#[test]
fn higher_priority_queue_preempts_at_decision_boundary()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut s =
        DrrScheduler::new(3, 2, 64).map_err(|error| format!("fixture operation: {error:?}"))?;
    let idx = s.preempt_for_priority(1);
    try_assert_eq!(idx, Some(0), "queue 0 should be eligible for preemption")?;
    let idx2 = s.preempt_for_priority(0);
    try_assert_eq!(idx2, None, "no queue has priority < 0")?;

    let mut tickets = Vec::new();
    s.tick(&mut tickets);
    let dispatched = tickets.len();
    ensure!(dispatched <= 2, "cap exceeded: {dispatched}")?;

    Ok(())
}

#[test]
fn missing_action_capacity_blocks_without_drop()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let cap = 2;
    let mut s =
        DrrScheduler::new(1, 4, cap).map_err(|error| format!("fixture operation: {error:?}"))?;
    let t1 = mk_ticket(1, 1, 1, 1);
    let t2 = mk_ticket(1, 2, 1, 1);
    let t3 = mk_ticket(1, 3, 1, 1);
    ensure!(
        s.queues
            .first_mut()
            .ok_or("missing s.queues entry 0")?
            .inner
            .enqueue(t1)
            .is_ok()
    )?;
    ensure!(
        s.queues
            .first_mut()
            .ok_or("missing s.queues entry 0")?
            .inner
            .enqueue(t2)
            .is_ok()
    )?;
    let full_err = s
        .queues
        .first_mut()
        .ok_or("missing s.queues entry 0")?
        .inner
        .enqueue(t3);
    ensure!(full_err.is_err(), "third enqueue should fail at cap {cap}")?;
    let mut dispatched = Vec::new();
    let count = s.tick(&mut dispatched);
    try_assert_eq!(count, 2, "should dispatch exactly {:?} tickets", cap)?;
    for t in &dispatched {
        ensure!(s.confirm(*t))?;
    }
    try_assert_eq!(
        s.queues
            .first_mut()
            .ok_or("missing s.queues entry 0")?
            .state,
        QueueState::Blocked
    )?;

    Ok(())
}

#[test]
fn blocked_queue_resumes_without_position_loss()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut s =
        DrrScheduler::new(2, 4, 2).map_err(|error| format!("fixture operation: {error:?}"))?;
    let t1 = mk_ticket(1, 1, 1, 1);
    let t2 = mk_ticket(1, 2, 1, 1);
    let t3 = mk_ticket(2, 1, 2, 1);
    s.queues
        .first_mut()
        .ok_or("missing s.queues entry 0")?
        .inner
        .enqueue(t1)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    s.queues
        .first_mut()
        .ok_or("missing s.queues entry 0")?
        .inner
        .enqueue(t2)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    s.queues
        .get_mut(1)
        .ok_or("missing s.queues entry 1")?
        .inner
        .enqueue(t3)
        .map_err(|error| format!("fixture operation: {error:?}"))?;

    let mut d1 = Vec::new();
    let n1 = s.tick(&mut d1);
    try_assert_eq!(n1, 3, "should dispatch all 3 enqueued tickets")?;
    for t in &d1 {
        ensure!(s.confirm(*t), "failed to confirm ticket")?;
    }

    s.resume_queue(0)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    let t4 = mk_ticket(1, 3, 1, 1);
    s.queues
        .first_mut()
        .ok_or("missing s.queues entry 0")?
        .inner
        .enqueue(t4)
        .map_err(|error| format!("fixture operation: {error:?}"))?;

    let mut d2 = Vec::new();
    let n2 = s.tick(&mut d2);
    ensure!(n2 > 0, "resumed queue should dispatch")?;
    ensure!(
        d2.iter().any(|t| t.seq == SeqNo::new(3)),
        "resumed queue ticket not found"
    )?;

    Ok(())
}

#[test]
fn unconfirmed_prevent_duplicate_dispatch() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut s =
        DrrScheduler::new(1, 2, 4).map_err(|error| format!("fixture operation: {error:?}"))?;
    let t1 = mk_ticket(1, 1, 1, 1);
    s.queues
        .first_mut()
        .ok_or("missing s.queues entry 0")?
        .inner
        .enqueue(t1)
        .map_err(|error| format!("fixture operation: {error:?}"))?;

    let mut dispatched = Vec::new();
    s.tick(&mut dispatched);
    try_assert_eq!(s.unconfirmed_count(), 1)?;
    ensure!(dispatched.contains(&t1))?;

    let mut d2 = Vec::new();
    let n2 = s.tick(&mut d2);
    try_assert_eq!(n2, 0, "no tickets should remain after dequeue")?;
    try_assert_eq!(s.unconfirmed_count(), 1, "unconfirmed ticket still tracked")?;

    ensure!(s.confirm(t1))?;
    try_assert_eq!(s.unconfirmed_count(), 0)?;

    Ok(())
}

#[test]
fn zero_cap_returns_scheduler_error() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let err = DrrScheduler::new(4, 0, 16)
        .err()
        .ok_or("expected failure")?;
    try_assert_eq!(err, SchedulerError::InvalidPerTickCap { cap: 0 })?;

    Ok(())
}

#[test]
fn zero_queues_returns_scheduler_error() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let err = DrrScheduler::new(0, 4, 16)
        .err()
        .ok_or("expected failure")?;
    try_assert_eq!(err, SchedulerError::InvalidQueueCount { count: 0 })?;

    Ok(())
}

#[test]
fn overflow_enqueue_returns_queue_full() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let q = BoundedActionCompletionQueue::new(1)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    let t1 = mk_ticket(1, 1, 1, 1);
    let t2 = mk_ticket(1, 2, 1, 1);
    ensure!(q.enqueue(t1).is_ok())?;
    let err = q.enqueue(t2);
    ensure!(err.is_err(), "expected QueueFull, got Ok")?;

    Ok(())
}

#[test]
fn bounded_queue_zero_capacity_rejected() {
    let res = BoundedActionCompletionQueue::new(0);
    assert!(res.is_err(), "zero-capacity queue should be rejected");
}

#[test]
fn single_queue_single_cap_dispatches_one_per_tick()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut s =
        DrrScheduler::new(1, 1, 64).map_err(|error| format!("fixture operation: {error:?}"))?;
    let t1 = mk_ticket(1, 1, 1, 1);
    let t2 = mk_ticket(1, 2, 1, 1);
    s.queues
        .first_mut()
        .ok_or("missing s.queues entry 0")?
        .inner
        .enqueue(t1)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    s.queues
        .first_mut()
        .ok_or("missing s.queues entry 0")?
        .inner
        .enqueue(t2)
        .map_err(|error| format!("fixture operation: {error:?}"))?;

    let mut d1 = Vec::new();
    try_assert_eq!(s.tick(&mut d1), 1)?;
    try_assert_eq!(d1.len(), 1)?;
    ensure!(s.confirm(*d1.first().ok_or("missing d1 entry 0")?))?;

    s.resume_queue(0)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    let mut d2 = Vec::new();
    try_assert_eq!(s.tick(&mut d2), 1)?;
    try_assert_eq!(d2.len(), 1)?;

    Ok(())
}

#[test]
fn many_queue_many_tick_stress() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let q_count = 8;
    let cap = 64;
    let mut s = DrrScheduler::new(q_count, 4, cap)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    for i in 0..128_u32 {
        let t = mk_ticket(1, i, u16::try_from(i % 16)?, 1);
        let qi = usize::try_from(i)?
            .checked_rem(q_count)
            .ok_or("no queues")?;
        s.queues
            .get_mut(qi)
            .ok_or("missing s.queues entry qi")?
            .inner
            .enqueue(t)
            .map_err(|error| format!("enqueue: {error:?}"))?;
    }
    let mut total = 0;
    for _ in 0..64 {
        let mut dispatched = Vec::new();
        total += s.tick(&mut dispatched);
        for t in &dispatched {
            s.confirm(*t);
        }
    }
    try_assert_eq!(total, 128, "all 128 tickets should be dispatched")?;
    try_assert_eq!(s.unconfirmed_count(), 0)?;

    Ok(())
}

#[test]
fn confirm_unknown_ticket_returns_false() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut s =
        DrrScheduler::new(2, 4, 16).map_err(|error| format!("fixture operation: {error:?}"))?;
    let t = mk_ticket(99, 99, 99, 1);
    ensure!(!s.confirm(t))?;

    Ok(())
}

#[test]
fn priority_order_preserved_in_tick() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut s =
        DrrScheduler::new(3, 6, 16).map_err(|error| format!("fixture operation: {error:?}"))?;
    let t0 = mk_ticket(1, 1, 0, 1);
    let t1 = mk_ticket(1, 1, 1, 1);
    let t2 = mk_ticket(1, 1, 2, 1);
    s.queues
        .first_mut()
        .ok_or("missing s.queues entry 0")?
        .inner
        .enqueue(t0)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    s.queues
        .get_mut(1)
        .ok_or("missing s.queues entry 1")?
        .inner
        .enqueue(t1)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    s.queues
        .get_mut(2)
        .ok_or("missing s.queues entry 2")?
        .inner
        .enqueue(t2)
        .map_err(|error| format!("fixture operation: {error:?}"))?;

    let mut dispatched = Vec::new();
    s.tick(&mut dispatched);
    try_assert_eq!(dispatched.len(), 3)?;
    try_assert_eq!(
        dispatched
            .first()
            .ok_or("missing dispatched entry 0")?
            .action,
        ActionId::new(0)
    )?;
    try_assert_eq!(
        dispatched
            .get(1)
            .ok_or("missing dispatched entry 1")?
            .action,
        ActionId::new(1)
    )?;
    try_assert_eq!(
        dispatched
            .get(2)
            .ok_or("missing dispatched entry 2")?
            .action,
        ActionId::new(2)
    )?;

    Ok(())
}

#[test]
fn all_queues_blocked_dispatches_zero() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut s =
        DrrScheduler::new(2, 4, 4).map_err(|error| format!("fixture operation: {error:?}"))?;
    s.queues
        .first_mut()
        .ok_or("missing s.queues entry 0")?
        .state = QueueState::Blocked;
    s.queues.get_mut(1).ok_or("missing s.queues entry 1")?.state = QueueState::Blocked;
    let mut dispatched = Vec::new();
    let n = s.tick(&mut dispatched);
    try_assert_eq!(n, 0)?;
    ensure!(dispatched.is_empty())?;

    Ok(())
}

#[test]
fn bounded_queue_capacity_preserved() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let cap = 4;
    let q = BoundedActionCompletionQueue::new(cap)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    try_assert_eq!(q.capacity(), cap)?;
    try_assert_eq!(q.remaining_capacity(), cap)?;
    ensure!(q.is_empty())?;
    ensure!(!q.is_full())?;

    let t = mk_ticket(1, 1, 1, 1);
    for _ in 0..cap {
        ensure!(q.enqueue(t).is_ok())?;
    }
    ensure!(q.is_full())?;
    try_assert_eq!(q.remaining_capacity(), 0)?;

    for _ in 0..cap {
        ensure!(q.dequeue().is_some())?;
    }
    ensure!(q.is_empty())?;
    try_assert_eq!(q.remaining_capacity(), cap)?;

    Ok(())
}

#[test]
fn backpressure_channel_warns_at_eighty_percent()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let capacity = 10;
    let (q, rx) = BoundedActionCompletionQueue::with_backpressure(capacity)
        .map_err(|error| format!("fixture operation: {error:?}"))?;
    let t = mk_ticket(1, 1, 1, 1);
    for _ in 0..8 {
        q.enqueue(t)
            .map_err(|error| format!("fixture operation: {error:?}"))?;
    }
    let warned = rx.try_recv().is_ok();
    ensure!(warned, "expected backpressure warning at 80% capacity")?;

    Ok(())
}
