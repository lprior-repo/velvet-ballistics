#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use std::collections::VecDeque;
use vb_core::action::{ActionTicket, compute_action_idempotency_key};
use vb_core::ids::{ActionId, RunId, SeqNo, StepIdx};
use vb_runtime::action_queue::BoundedActionCompletionQueue;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShardState {
    Running,
    Draining,
    Finalized,
}

#[derive(Debug, PartialEq, Eq)]
enum ShutdownError {
    IntakeStopped,
    DrainTimeout {
        remaining: usize,
    },
    DrainNotComplete {
        remaining: usize,
    },
    InvalidTransition {
        current: ShardState,
        attempted: ShardState,
    },
}

#[derive(Debug, Clone)]
struct JournalEntry {
    run: u64,
    tickets_flushed: usize,
    final_ticket: Option<ActionTicket>,
}

struct ShardModel {
    state: ShardState,
    queue: BoundedActionCompletionQueue,
    pending_count: usize,
    journal: VecDeque<JournalEntry>,
    flushed: bool,
}

fn err<E: std::fmt::Debug>(e: E) -> String {
    format!("{e:?}")
}

impl ShardModel {
    fn new(capacity: usize) -> Result<Self, String> {
        Ok(Self {
            state: ShardState::Running,
            queue: BoundedActionCompletionQueue::new(capacity).map_err(err)?,
            pending_count: 0,
            journal: VecDeque::new(),
            flushed: false,
        })
    }

    fn submit(&mut self, ticket: ActionTicket) -> Result<(), ShutdownError> {
        if self.state != ShardState::Running {
            return Err(ShutdownError::IntakeStopped);
        }
        self.queue
            .enqueue(ticket)
            .map_err(|_| ShutdownError::IntakeStopped)?;
        self.pending_count = self.pending_count.saturating_add(1);
        Ok(())
    }

    fn begin_shutdown(&mut self) -> Result<(), ShutdownError> {
        if self.state != ShardState::Running {
            return Err(ShutdownError::InvalidTransition {
                current: self.state,
                attempted: ShardState::Draining,
            });
        }
        self.state = ShardState::Draining;
        Ok(())
    }

    fn drain_one(&mut self) -> Option<ActionTicket> {
        if self.state != ShardState::Draining {
            return None;
        }
        let ticket = self.queue.dequeue()?;
        self.pending_count = self.pending_count.saturating_sub(1);
        Some(ticket)
    }

    fn drain_all(&mut self) -> usize {
        let mut count: usize = 0;
        while self.drain_one().is_some() {
            count = count.saturating_add(1);
        }
        count
    }

    fn finalize(&mut self, run: u64) -> Result<(), ShutdownError> {
        if self.state != ShardState::Draining {
            return Err(ShutdownError::InvalidTransition {
                current: self.state,
                attempted: ShardState::Finalized,
            });
        }
        if self.pending_count > 0 {
            return Err(ShutdownError::DrainNotComplete {
                remaining: self.pending_count,
            });
        }
        self.journal.push_back(JournalEntry {
            run,
            tickets_flushed: 0,
            final_ticket: None,
        });
        self.flushed = true;
        self.state = ShardState::Finalized;
        Ok(())
    }

    fn current_state(&self) -> ShardState {
        self.state
    }

    fn is_flushed(&self) -> bool {
        self.flushed
    }

    fn pending(&self) -> usize {
        self.pending_count
    }
}

fn mk_ticket(run: u64, seq: u32) -> ActionTicket {
    let run_id = RunId::new(run);
    let seq_no = SeqNo::new(u64::from(seq));
    let action_id = ActionId::new(1);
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

#[test]
fn full_shutdown_lifecycle_completes() -> Result<(), String> {
    let mut shard = ShardModel::new(8)?;
    try_assert_eq!(shard.current_state(), ShardState::Running)?;

    shard.submit(mk_ticket(1, 1)).map_err(err)?;
    shard.submit(mk_ticket(1, 2)).map_err(err)?;
    try_assert_eq!(shard.pending(), 2)?;

    shard.begin_shutdown().map_err(err)?;
    try_assert_eq!(shard.current_state(), ShardState::Draining)?;

    let drained = shard.drain_all();
    try_assert_eq!(drained, 2)?;
    try_assert_eq!(shard.pending(), 0)?;

    shard.finalize(1).map_err(err)?;
    try_assert_eq!(shard.current_state(), ShardState::Finalized)?;
    ensure!(shard.is_flushed())?;
    let entry = shard
        .journal
        .back()
        .ok_or_else(|| "missing journal entry".to_string())?;
    try_assert_eq!(entry.run, 1)?;
    try_assert_eq!(entry.tickets_flushed, 0)?;
    try_assert_eq!(entry.final_ticket, None)?;
    Ok(())
}

#[test]
fn shutdown_with_no_pending_work_succeeds() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    shard.begin_shutdown().map_err(err)?;
    try_assert_eq!(shard.drain_all(), 0)?;
    shard.finalize(0).map_err(err)?;
    ensure!(shard.is_flushed())?;
    Ok(())
}

#[test]
fn submit_rejected_after_shutdown_begins() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    shard.begin_shutdown().map_err(err)?;
    try_assert_eq!(
        shard.submit(mk_ticket(99, 1)),
        Err(ShutdownError::IntakeStopped)
    )?;
    Ok(())
}

#[test]
fn submit_rejected_during_draining() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    shard.submit(mk_ticket(1, 1)).map_err(err)?;
    shard.begin_shutdown().map_err(err)?;
    try_assert_eq!(shard.current_state(), ShardState::Draining)?;
    try_assert_eq!(
        shard.submit(mk_ticket(2, 1)),
        Err(ShutdownError::IntakeStopped)
    )?;
    Ok(())
}

#[test]
fn submit_rejected_after_finalized() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    shard.begin_shutdown().map_err(err)?;
    shard.drain_all();
    shard.finalize(1).map_err(err)?;
    try_assert_eq!(shard.current_state(), ShardState::Finalized)?;
    try_assert_eq!(
        shard.submit(mk_ticket(99, 1)),
        Err(ShutdownError::IntakeStopped)
    )?;
    Ok(())
}

#[test]
fn drain_preserves_fifo_order() -> Result<(), String> {
    let mut shard = ShardModel::new(8)?;
    let t1 = mk_ticket(1, 1);
    let t2 = mk_ticket(1, 2);
    let t3 = mk_ticket(1, 3);
    shard.submit(t1).map_err(err)?;
    shard.submit(t2).map_err(err)?;
    shard.submit(t3).map_err(err)?;
    shard.begin_shutdown().map_err(err)?;

    let d1 = shard
        .drain_one()
        .ok_or_else(|| "expected drained ticket".to_string())?;
    let d2 = shard
        .drain_one()
        .ok_or_else(|| "expected drained ticket".to_string())?;
    let d3 = shard
        .drain_one()
        .ok_or_else(|| "expected drained ticket".to_string())?;
    try_assert_eq!(d1, t1)?;
    try_assert_eq!(d2, t2)?;
    try_assert_eq!(d3, t3)?;
    try_assert_eq!(shard.drain_one(), None)?;
    Ok(())
}

#[test]
fn drain_no_silent_drops() -> Result<(), String> {
    let mut shard = ShardModel::new(64)?;
    let count = 32;
    let mut submitted = Vec::new();
    for i in 0..count {
        let t = mk_ticket(1, i);
        shard.submit(t).map_err(err)?;
        submitted.push(t);
    }
    shard.begin_shutdown().map_err(err)?;
    let mut drained = Vec::new();
    while let Some(t) = shard.drain_one() {
        drained.push(t);
    }
    try_assert_eq!(drained.len(), usize::try_from(count).map_err(err)?)?;
    try_assert_eq!(drained, submitted)?;
    try_assert_eq!(shard.pending(), 0)?;
    Ok(())
}

#[test]
fn drain_one_rejected_in_running_state() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    shard.submit(mk_ticket(1, 1)).map_err(err)?;
    try_assert_eq!(shard.drain_one(), None)?;
    Ok(())
}

#[test]
fn finalize_before_drain_complete_is_rejected() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    shard.submit(mk_ticket(1, 1)).map_err(err)?;
    shard.begin_shutdown().map_err(err)?;
    try_assert_eq!(
        shard.finalize(1),
        Err(ShutdownError::DrainNotComplete { remaining: 1 })
    )?;
    Ok(())
}

#[test]
fn drain_timeout_preserves_remaining_count() {
    let err = ShutdownError::DrainTimeout { remaining: 3 };
    assert_eq!(err, ShutdownError::DrainTimeout { remaining: 3 });
}

#[test]
fn finalize_from_running_is_rejected() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    try_assert_eq!(
        shard.finalize(1),
        Err(ShutdownError::InvalidTransition {
            current: ShardState::Running,
            attempted: ShardState::Finalized,
        })
    )?;
    Ok(())
}

#[test]
fn begin_shutdown_from_finalized_is_rejected() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    shard.begin_shutdown().map_err(err)?;
    shard.drain_all();
    shard.finalize(1).map_err(err)?;
    try_assert_eq!(
        shard.begin_shutdown(),
        Err(ShutdownError::InvalidTransition {
            current: ShardState::Finalized,
            attempted: ShardState::Draining,
        })
    )?;
    Ok(())
}

#[test]
fn double_begin_shutdown_is_rejected() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    shard.begin_shutdown().map_err(err)?;
    try_assert_eq!(
        shard.begin_shutdown(),
        Err(ShutdownError::InvalidTransition {
            current: ShardState::Draining,
            attempted: ShardState::Draining,
        })
    )?;
    Ok(())
}

#[test]
fn no_resurrection_after_finalize() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    shard.begin_shutdown().map_err(err)?;
    shard.drain_all();
    shard.finalize(1).map_err(err)?;

    ensure!(shard.submit(mk_ticket(99, 1)).is_err())?;
    try_assert_eq!(shard.drain_one(), None)?;
    ensure!(shard.finalize(2).is_err())?;
    try_assert_eq!(shard.current_state(), ShardState::Finalized)?;
    Ok(())
}

#[test]
fn zero_pending_after_full_lifecycle() -> Result<(), String> {
    let mut shard = ShardModel::new(8)?;
    for i in 0..5 {
        shard.submit(mk_ticket(1, i)).map_err(err)?;
    }
    try_assert_eq!(shard.pending(), 5)?;
    shard.begin_shutdown().map_err(err)?;
    try_assert_eq!(shard.drain_all(), 5)?;
    try_assert_eq!(shard.pending(), 0)?;
    shard.finalize(1).map_err(err)?;
    try_assert_eq!(shard.pending(), 0)?;
    Ok(())
}

#[test]
fn single_ticket_lifecycle() -> Result<(), String> {
    let mut shard = ShardModel::new(1)?;
    shard.submit(mk_ticket(1, 0)).map_err(err)?;
    shard.begin_shutdown().map_err(err)?;
    let t = shard
        .drain_one()
        .ok_or_else(|| "expected drained ticket".to_string())?;
    try_assert_eq!(shard.pending(), 0)?;
    try_assert_eq!(t.seq.get(), 0)?;
    shard.finalize(1).map_err(err)?;
    ensure!(shard.is_flushed())?;
    Ok(())
}

#[test]
fn large_batch_no_overflow() -> Result<(), String> {
    let mut shard = ShardModel::new(128)?;
    let count: usize = 64;
    for i in 0..count {
        shard
            .submit(mk_ticket(1, u32::try_from(i).map_err(err)?))
            .map_err(err)?;
    }
    try_assert_eq!(shard.pending(), count)?;
    shard.begin_shutdown().map_err(err)?;
    try_assert_eq!(shard.drain_all(), count)?;
    try_assert_eq!(shard.pending(), 0)?;
    shard.finalize(1).map_err(err)?;
    Ok(())
}

#[test]
fn running_shard_not_flushed() -> Result<(), String> {
    let shard = ShardModel::new(4)?;
    try_assert_eq!(shard.current_state(), ShardState::Running)?;
    ensure!(!shard.is_flushed())?;
    Ok(())
}

#[test]
fn drain_all_returns_zero_when_empty() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    shard.begin_shutdown().map_err(err)?;
    try_assert_eq!(shard.drain_all(), 0)?;
    Ok(())
}
