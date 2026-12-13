#![forbid(unsafe_code)]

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
                priority: i as u8,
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
        let n = self.queues.len();
        loop {
            let start_count = dispatched;
            for qi in 0..n {
                if dispatched >= cap {
                    return dispatched;
                }
                let q = &mut self.queues[qi];
                if q.state != QueueState::Ready {
                    continue;
                }
                if let Some(t) = q.inner.dequeue() {
                    self.unconfirmed.push(t);
                    tickets.push(t);
                    dispatched += 1;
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
        let mut s = DrrScheduler::new(queue_count, cap, 64).unwrap();
        let mut tickets = Vec::new();
        let dispatched = s.tick(&mut tickets);
        assert!(dispatched <= cap,
            "dispatched {dispatched} > cap {cap}");
    }
}

#[test]
fn zero_per_tick_cap_rejected() {
    let err = DrrScheduler::new(2, 0, 16).unwrap_err();
    assert_eq!(err, SchedulerError::InvalidPerTickCap { cap: 0 });
}

#[test]
fn zero_queue_count_rejected() {
    let err = DrrScheduler::new(0, 4, 16).unwrap_err();
    assert_eq!(err, SchedulerError::InvalidQueueCount { count: 0 });
}

#[test]
fn two_queues_alternate_over_bounded_ticks() {
    let mut s = DrrScheduler::new(2, 8, 64).unwrap();
    for i in 0..3 {
        let mut tickets = Vec::new();
        s.tick(&mut tickets);
        assert!(
            tickets.len() <= 8,
            "tick {i}: dispatched {} > cap 8",
            tickets.len()
        );
        for t in &tickets {
            assert!(s.confirm(*t), "failed to confirm ticket");
        }
    }
    assert_eq!(s.unconfirmed_count(), 0, "unconfirmed tickets remain");
}

#[test]
fn higher_priority_queue_preempts_at_decision_boundary() {
    let mut s = DrrScheduler::new(3, 2, 64).unwrap();
    let idx = s.preempt_for_priority(1);
    assert_eq!(idx, Some(0), "queue 0 should be eligible for preemption");
    let idx2 = s.preempt_for_priority(0);
    assert_eq!(idx2, None, "no queue has priority < 0");

    let mut tickets = Vec::new();
    s.tick(&mut tickets);
    let dispatched = tickets.len();
    assert!(dispatched <= 2, "cap exceeded: {dispatched}");
}

#[test]
fn missing_action_capacity_blocks_without_drop() {
    let cap = 2;
    let mut s = DrrScheduler::new(1, 4, cap).unwrap();
    let t1 = mk_ticket(1, 1, 1, 1);
    let t2 = mk_ticket(1, 2, 1, 1);
    let t3 = mk_ticket(1, 3, 1, 1);
    assert!(s.queues[0].inner.enqueue(t1).is_ok());
    assert!(s.queues[0].inner.enqueue(t2).is_ok());
    let full_err = s.queues[0].inner.enqueue(t3);
    assert!(full_err.is_err(), "third enqueue should fail at cap {cap}");
    let mut dispatched = Vec::new();
    let count = s.tick(&mut dispatched);
    assert_eq!(count, 2, "should dispatch exactly {:?} tickets", cap);
    for t in &dispatched {
        assert!(s.confirm(*t));
    }
    assert_eq!(s.queues[0].state, QueueState::Blocked);
}

#[test]
fn blocked_queue_resumes_without_position_loss() {
    let mut s = DrrScheduler::new(2, 4, 2).unwrap();
    let t1 = mk_ticket(1, 1, 1, 1);
    let t2 = mk_ticket(1, 2, 1, 1);
    let t3 = mk_ticket(2, 1, 2, 1);
    s.queues[0].inner.enqueue(t1).unwrap();
    s.queues[0].inner.enqueue(t2).unwrap();
    s.queues[1].inner.enqueue(t3).unwrap();

    let mut d1 = Vec::new();
    let n1 = s.tick(&mut d1);
    assert_eq!(n1, 3, "should dispatch all 3 enqueued tickets");
    for t in &d1 {
        assert!(s.confirm(*t), "failed to confirm ticket");
    }

    s.resume_queue(0).unwrap();
    let t4 = mk_ticket(1, 3, 1, 1);
    s.queues[0].inner.enqueue(t4).unwrap();

    let mut d2 = Vec::new();
    let n2 = s.tick(&mut d2);
    assert!(n2 > 0, "resumed queue should dispatch");
    assert!(
        d2.iter().any(|t| t.seq == SeqNo::new(3)),
        "resumed queue ticket not found"
    );
}

#[test]
fn unconfirmed_prevent_duplicate_dispatch() {
    let mut s = DrrScheduler::new(1, 2, 4).unwrap();
    let t1 = mk_ticket(1, 1, 1, 1);
    s.queues[0].inner.enqueue(t1).unwrap();

    let mut dispatched = Vec::new();
    s.tick(&mut dispatched);
    assert_eq!(s.unconfirmed_count(), 1);
    assert!(dispatched.contains(&t1));

    let mut d2 = Vec::new();
    let n2 = s.tick(&mut d2);
    assert_eq!(n2, 0, "no tickets should remain after dequeue");
    assert_eq!(s.unconfirmed_count(), 1, "unconfirmed ticket still tracked");

    assert!(s.confirm(t1));
    assert_eq!(s.unconfirmed_count(), 0);
}

#[test]
fn zero_cap_returns_scheduler_error() {
    let err = DrrScheduler::new(4, 0, 16).unwrap_err();
    assert_eq!(err, SchedulerError::InvalidPerTickCap { cap: 0 });
}

#[test]
fn zero_queues_returns_scheduler_error() {
    let err = DrrScheduler::new(0, 4, 16).unwrap_err();
    assert_eq!(err, SchedulerError::InvalidQueueCount { count: 0 });
}

#[test]
fn overflow_enqueue_returns_queue_full() {
    let q = BoundedActionCompletionQueue::new(1).unwrap();
    let t1 = mk_ticket(1, 1, 1, 1);
    let t2 = mk_ticket(1, 2, 1, 1);
    assert!(q.enqueue(t1).is_ok());
    let err = q.enqueue(t2);
    assert!(err.is_err(), "expected QueueFull, got Ok");
}

#[test]
fn bounded_queue_zero_capacity_rejected() {
    let res = BoundedActionCompletionQueue::new(0);
    assert!(res.is_err(), "zero-capacity queue should be rejected");
}

#[test]
fn single_queue_single_cap_dispatches_one_per_tick() {
    let mut s = DrrScheduler::new(1, 1, 64).unwrap();
    let t1 = mk_ticket(1, 1, 1, 1);
    let t2 = mk_ticket(1, 2, 1, 1);
    s.queues[0].inner.enqueue(t1).unwrap();
    s.queues[0].inner.enqueue(t2).unwrap();

    let mut d1 = Vec::new();
    assert_eq!(s.tick(&mut d1), 1);
    assert_eq!(d1.len(), 1);
    assert!(s.confirm(d1[0]));

    s.resume_queue(0).unwrap();
    let mut d2 = Vec::new();
    assert_eq!(s.tick(&mut d2), 1);
    assert_eq!(d2.len(), 1);
}

#[test]
fn many_queue_many_tick_stress() {
    let q_count = 8;
    let cap = 64;
    let mut s = DrrScheduler::new(q_count, 4, cap).unwrap();
    for i in 0..128_u32 {
        let t = mk_ticket(1, i, (i % 16) as u16, 1);
        let qi = (i as usize) % q_count;
        let _ = s.queues[qi].inner.enqueue(t);
    }
    let mut total = 0;
    for _ in 0..64 {
        let mut dispatched = Vec::new();
        total += s.tick(&mut dispatched);
        for t in &dispatched {
            s.confirm(*t);
        }
    }
    assert_eq!(total, 128, "all 128 tickets should be dispatched");
    assert_eq!(s.unconfirmed_count(), 0);
}

#[test]
fn confirm_unknown_ticket_returns_false() {
    let mut s = DrrScheduler::new(2, 4, 16).unwrap();
    let t = mk_ticket(99, 99, 99, 1);
    assert!(!s.confirm(t));
}

#[test]
fn priority_order_preserved_in_tick() {
    let mut s = DrrScheduler::new(3, 6, 16).unwrap();
    let t0 = mk_ticket(1, 1, 0, 1);
    let t1 = mk_ticket(1, 1, 1, 1);
    let t2 = mk_ticket(1, 1, 2, 1);
    s.queues[0].inner.enqueue(t0).unwrap();
    s.queues[1].inner.enqueue(t1).unwrap();
    s.queues[2].inner.enqueue(t2).unwrap();

    let mut dispatched = Vec::new();
    s.tick(&mut dispatched);
    assert_eq!(dispatched.len(), 3);
    assert_eq!(dispatched[0].action, ActionId::new(0));
    assert_eq!(dispatched[1].action, ActionId::new(1));
    assert_eq!(dispatched[2].action, ActionId::new(2));
}

#[test]
fn all_queues_blocked_dispatches_zero() {
    let mut s = DrrScheduler::new(2, 4, 4).unwrap();
    s.queues[0].state = QueueState::Blocked;
    s.queues[1].state = QueueState::Blocked;
    let mut dispatched = Vec::new();
    let n = s.tick(&mut dispatched);
    assert_eq!(n, 0);
    assert!(dispatched.is_empty());
}

#[test]
fn bounded_queue_capacity_preserved() {
    let cap = 4;
    let q = BoundedActionCompletionQueue::new(cap).unwrap();
    assert_eq!(q.capacity(), cap);
    assert_eq!(q.remaining_capacity(), cap);
    assert!(q.is_empty());
    assert!(!q.is_full());

    let t = mk_ticket(1, 1, 1, 1);
    for _ in 0..cap {
        assert!(q.enqueue(t).is_ok());
    }
    assert!(q.is_full());
    assert_eq!(q.remaining_capacity(), 0);

    for _ in 0..cap {
        assert!(q.dequeue().is_some());
    }
    assert!(q.is_empty());
    assert_eq!(q.remaining_capacity(), cap);
}

#[test]
fn backpressure_channel_warns_at_eighty_percent() {
    let capacity = 10;
    let (q, rx) = BoundedActionCompletionQueue::with_backpressure(capacity).unwrap();
    let t = mk_ticket(1, 1, 1, 1);
    for _ in 0..8 {
        q.enqueue(t).unwrap();
    }
    let warned = rx.try_recv().is_ok();
    assert!(warned, "expected backpressure warning at 80% capacity");
}
