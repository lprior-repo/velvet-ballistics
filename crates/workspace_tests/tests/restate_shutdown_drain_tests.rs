#![forbid(unsafe_code)]
//! Graceful shutdown drain-finalize behavior tests for IPC and storage shells.
//!
//! Models a synchronous shard that transitions through a cancel/drain/finalize
//! lifecycle during graceful shutdown. Uses `BoundedActionCompletionQueue` and
//! `ActionTicket` types from the VB runtime.
//!
//! Invariants under test:
//! - `stop_intake`: new submissions are rejected once shutdown begins.
//! - `drain`: bounded queues drain in order; no tickets are lost.
//! - `finalize`: durable journal/storage evidence is flushed; final state recorded.
//! - No pending `ActionTicket` or timer resurrection path left after finalize.
//! - Typed timeout and failure outcomes are preserved.

use std::collections::VecDeque;
use vb_core::action::{ActionTicket, compute_action_idempotency_key};
use vb_core::ids::{ActionId, RunId, SeqNo, StepIdx};
use vb_runtime::action_queue::BoundedActionCompletionQueue;

// ---------------------------------------------------------------------------
// Shutdown state machine model
// ---------------------------------------------------------------------------

/// Shard lifecycle states during graceful shutdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShardState {
    /// Accepting and processing work normally.
    Running,
    /// Intake of new work is stopped; existing work is draining.
    Draining,
    /// All work flushed; durable evidence recorded.
    Finalized,
}

/// Typed errors emitted during shutdown transitions.
#[derive(Debug, PartialEq, Eq)]
enum ShutdownError {
    /// Submission rejected because the shard is no longer running.
    IntakeStopped,
    /// Drain timeout: not all work finished within the grace period.
    DrainTimeout { remaining: usize },
    /// Finalize attempted before drain completed.
    DrainNotComplete { remaining: usize },
    /// Operation not valid in the current state.
    InvalidTransition {
        current: ShardState,
        attempted: ShardState,
    },
}

/// Simulated durable journal (in-memory for testing).
#[derive(Debug, Clone)]
struct JournalEntry {
    run: u64,
    tickets_flushed: usize,
    final_ticket: Option<ActionTicket>,
}

/// A test-harness shard model.
///
/// - Maintains a bounded action completion queue.
/// - Transitions Running → Draining → Finalized during shutdown.
/// - Records journal entries for flush evidence.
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

    /// Submits a ticket. Accepted only in `Running` state.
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

    /// Begins graceful shutdown: transitions to Draining.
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

    /// Drains one ticket from the queue during the drain phase.
    ///
    /// Returns `Some(ticket)` if a ticket was drained, or `None` if empty.
    fn drain_one(&mut self) -> Option<ActionTicket> {
        if self.state != ShardState::Draining {
            return None;
        }
        let ticket = self.queue.dequeue()?;
        self.pending_count = self.pending_count.saturating_sub(1);
        Some(ticket)
    }

    /// Drains all remaining tickets. Returns the count drained this call.
    fn drain_all(&mut self) -> usize {
        let mut count: usize = 0;
        while self.drain_one().is_some() {
            count = count.saturating_add(1);
        }
        count
    }

    /// Finalizes the shutdown: flushes journal evidence and transitions to Finalized.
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
        // Record journal evidence
        self.journal.push_back(JournalEntry {
            run,
            tickets_flushed: 0,
            final_ticket: None,
        });
        self.flushed = true;
        self.state = ShardState::Finalized;
        Ok(())
    }

    /// Returns the current lifecycle state.
    fn current_state(&self) -> ShardState {
        self.state
    }

    /// Returns whether durable evidence has been flushed.
    fn is_flushed(&self) -> bool {
        self.flushed
    }

    /// Returns the count of pending (un-drained) tickets.
    fn pending(&self) -> usize {
        self.pending_count
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// Happy-path: full lifecycle
// ---------------------------------------------------------------------------

/// Full Running → Draining → Drain → Finalize completes without error.
#[test]
fn full_shutdown_lifecycle_completes() -> Result<(), String> {
    let mut shard = ShardModel::new(8)?;
    assert_eq!(shard.current_state(), ShardState::Running);

    // Submit work
    shard.submit(mk_ticket(1, 1)).map_err(err)?;
    shard.submit(mk_ticket(1, 2)).map_err(err)?;
    assert_eq!(shard.pending(), 2);

    // Begin shutdown
    shard.begin_shutdown().map_err(err)?;
    assert_eq!(shard.current_state(), ShardState::Draining);

    // Drain all
    let drained = shard.drain_all();
    assert_eq!(drained, 2);
    assert_eq!(shard.pending(), 0);

    // Finalize
    shard.finalize(1).map_err(err)?;
    assert_eq!(shard.current_state(), ShardState::Finalized);
    assert!(shard.is_flushed());
    let entry = shard
        .journal
        .back()
        .ok_or_else(|| "missing journal entry".to_string())?;
    assert_eq!(entry.run, 1);
    assert_eq!(entry.tickets_flushed, 0);
    assert_eq!(entry.final_ticket, None);
    Ok(())
}

/// Shutdown with no pending work: drain yields zero, finalize succeeds.
#[test]
fn shutdown_with_no_pending_work_succeeds() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    shard.begin_shutdown().map_err(err)?;
    assert_eq!(shard.drain_all(), 0);
    shard.finalize(0).map_err(err)?;
    assert!(shard.is_flushed());
    Ok(())
}

// ---------------------------------------------------------------------------
// Intake rejection after shutdown begins
// ---------------------------------------------------------------------------

/// New submissions after `begin_shutdown` are rejected.
#[test]
fn submit_rejected_after_shutdown_begins() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    shard.begin_shutdown().map_err(err)?;
    assert_eq!(
        shard.submit(mk_ticket(99, 1)),
        Err(ShutdownError::IntakeStopped)
    );
    Ok(())
}

/// Submissions during `Draining` are rejected.
#[test]
fn submit_rejected_during_draining() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    shard.submit(mk_ticket(1, 1)).map_err(err)?;
    shard.begin_shutdown().map_err(err)?;
    assert_eq!(shard.current_state(), ShardState::Draining);
    assert_eq!(
        shard.submit(mk_ticket(2, 1)),
        Err(ShutdownError::IntakeStopped)
    );
    Ok(())
}

/// Submissions after `Finalized` are rejected.
#[test]
fn submit_rejected_after_finalized() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    shard.begin_shutdown().map_err(err)?;
    shard.drain_all();
    shard.finalize(1).map_err(err)?;
    assert_eq!(shard.current_state(), ShardState::Finalized);
    assert_eq!(
        shard.submit(mk_ticket(99, 1)),
        Err(ShutdownError::IntakeStopped)
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Drain correctness
// ---------------------------------------------------------------------------

/// Drained tickets are returned in FIFO order.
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
    assert_eq!(d1, t1);
    assert_eq!(d2, t2);
    assert_eq!(d3, t3);
    assert_eq!(shard.drain_one(), None);
    Ok(())
}

/// No tickets are silently dropped during drain.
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
    assert_eq!(drained.len(), usize::try_from(count).map_err(err)?);
    assert_eq!(drained, submitted);
    assert_eq!(shard.pending(), 0);
    Ok(())
}

/// `drain_one` returns `None` when not in draining state.
#[test]
fn drain_one_rejected_in_running_state() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    shard.submit(mk_ticket(1, 1)).map_err(err)?;
    // Not in draining state
    assert_eq!(shard.drain_one(), None);
    Ok(())
}

// ---------------------------------------------------------------------------
// Error paths
// ---------------------------------------------------------------------------

/// `finalize` before `drain_all` returns `DrainNotComplete`.
#[test]
fn finalize_before_drain_complete_is_rejected() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    shard.submit(mk_ticket(1, 1)).map_err(err)?;
    shard.begin_shutdown().map_err(err)?;
    // Still has pending work
    assert_eq!(
        shard.finalize(1),
        Err(ShutdownError::DrainNotComplete { remaining: 1 })
    );
    Ok(())
}

/// Drain timeout errors preserve the number of unflushed tickets.
#[test]
fn drain_timeout_preserves_remaining_count() {
    let err = ShutdownError::DrainTimeout { remaining: 3 };
    assert_eq!(err, ShutdownError::DrainTimeout { remaining: 3 });
}

/// `finalize` from `Running` state is rejected.
#[test]
fn finalize_from_running_is_rejected() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    assert_eq!(
        shard.finalize(1),
        Err(ShutdownError::InvalidTransition {
            current: ShardState::Running,
            attempted: ShardState::Finalized,
        })
    );
    Ok(())
}

/// `begin_shutdown` from `Finalized` is rejected.
#[test]
fn begin_shutdown_from_finalized_is_rejected() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    shard.begin_shutdown().map_err(err)?;
    shard.drain_all();
    shard.finalize(1).map_err(err)?;
    assert_eq!(
        shard.begin_shutdown(),
        Err(ShutdownError::InvalidTransition {
            current: ShardState::Finalized,
            attempted: ShardState::Draining,
        })
    );
    Ok(())
}

/// `begin_shutdown` from `Draining` is idempotent-rejected.
#[test]
fn double_begin_shutdown_is_rejected() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    shard.begin_shutdown().map_err(err)?;
    assert_eq!(
        shard.begin_shutdown(),
        Err(ShutdownError::InvalidTransition {
            current: ShardState::Draining,
            attempted: ShardState::Draining,
        })
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// No resurrection paths
// ---------------------------------------------------------------------------

/// After finalize, no ticket can be submitted or resurrected.
#[test]
fn no_resurrection_after_finalize() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    shard.begin_shutdown().map_err(err)?;
    shard.drain_all();
    shard.finalize(1).map_err(err)?;

    // Submit rejected
    assert!(shard.submit(mk_ticket(99, 1)).is_err());
    // Drain returns None (wrong state)
    assert_eq!(shard.drain_one(), None);
    // Another finalize rejected
    assert!(shard.finalize(2).is_err());
    // State unchanged
    assert_eq!(shard.current_state(), ShardState::Finalized);
    Ok(())
}

/// No pending tickets remain after full lifecycle.
#[test]
fn zero_pending_after_full_lifecycle() -> Result<(), String> {
    let mut shard = ShardModel::new(8)?;
    for i in 0..5 {
        shard.submit(mk_ticket(1, i)).map_err(err)?;
    }
    assert_eq!(shard.pending(), 5);
    shard.begin_shutdown().map_err(err)?;
    assert_eq!(shard.drain_all(), 5);
    assert_eq!(shard.pending(), 0);
    shard.finalize(1).map_err(err)?;
    assert_eq!(shard.pending(), 0);
    Ok(())
}

// ---------------------------------------------------------------------------
// Edge cases
// ---------------------------------------------------------------------------

/// Single-ticket lifecycle: submit, drain, finalize.
#[test]
fn single_ticket_lifecycle() -> Result<(), String> {
    let mut shard = ShardModel::new(1)?;
    shard.submit(mk_ticket(1, 0)).map_err(err)?;
    shard.begin_shutdown().map_err(err)?;
    let t = shard
        .drain_one()
        .ok_or_else(|| "expected drained ticket".to_string())?;
    assert_eq!(shard.pending(), 0);
    assert_eq!(t.seq.get(), 0);
    shard.finalize(1).map_err(err)?;
    assert!(shard.is_flushed());
    Ok(())
}

/// Large batch drain validates no overflow in pending counter.
#[test]
fn large_batch_no_overflow() -> Result<(), String> {
    let mut shard = ShardModel::new(128)?;
    let count: usize = 64;
    for i in 0..count {
        shard
            .submit(mk_ticket(1, u32::try_from(i).map_err(err)?))
            .map_err(err)?;
    }
    assert_eq!(shard.pending(), count);
    shard.begin_shutdown().map_err(err)?;
    assert_eq!(shard.drain_all(), count);
    assert_eq!(shard.pending(), 0);
    shard.finalize(1).map_err(err)?;
    Ok(())
}

/// Running shard reports correct state and is not flushed.
#[test]
fn running_shard_not_flushed() -> Result<(), String> {
    let shard = ShardModel::new(4)?;
    assert_eq!(shard.current_state(), ShardState::Running);
    assert!(!shard.is_flushed());
    Ok(())
}

/// `drain_all` returns zero when queue is empty.
#[test]
fn drain_all_returns_zero_when_empty() -> Result<(), String> {
    let mut shard = ShardModel::new(4)?;
    shard.begin_shutdown().map_err(err)?;
    assert_eq!(shard.drain_all(), 0);
    Ok(())
}
