//! `ShardCommandQueue` with two senders and the shard's pop on three threads.

#[cfg(test)]
use crate::quota::SharedQuotaLedger;
#[cfg(test)]
use crate::shard::types::{PendingQuotaReservation, ShardCommand, ShardCommandQueue};
#[cfg(test)]
use loom::thread;
#[cfg(test)]
use std::sync::Arc;
#[cfg(test)]
use vb_core::ids::RunId;

#[cfg(test)]
const RUN: RunId = RunId::new(7);

#[cfg(test)]
fn inspect(correlation: u64) -> ShardCommand {
    ShardCommand::Inspect {
        run: RUN,
        correlation,
    }
}

#[test]
fn accepted_commands_are_popped_or_still_counted() {
    loom::model(|| {
        let queue = Arc::new(ShardCommandQueue::new(2).unwrap());
        let senders: Vec<_> = (0..2)
            .map(|correlation| {
                let queue = Arc::clone(&queue);
                // The run may have one command waiting, although the queue has room for two.
                thread::spawn(move || {
                    let sent = queue.enqueue_with_limit(inspect(correlation), Some(1));
                    assert!(queue.pending_for(RUN) <= 1, "per-run limit overrun");
                    usize::from(sent.is_ok())
                })
            })
            .collect();
        let popped = usize::from(queue.pop().is_some());
        let accepted: usize = senders.into_iter().map(|t| t.join().unwrap()).sum();
        assert!(accepted >= 1, "an empty queue refused both senders");
        assert_eq!(queue.len() + popped, accepted);
        assert_eq!(queue.pending_for(RUN) as usize, queue.len());
    });
}

#[test]
fn only_queued_commands_hold_quota() {
    loom::model(|| {
        let queue = Arc::new(ShardCommandQueue::new(1).unwrap());
        let ledger = SharedQuotaLedger::new();
        let reservation = PendingQuotaReservation {
            tenant: None,
            cost_units: 5,
        };
        let senders: Vec<_> = (0..2)
            .map(|correlation| {
                let (queue, ledger) = (Arc::clone(&queue), ledger.clone());
                thread::spawn(move || {
                    let sent = queue.enqueue_with_reservation(
                        inspect(correlation),
                        None,
                        Some(reservation),
                        Some(&ledger),
                    );
                    usize::from(sent.is_ok())
                })
            })
            .collect();
        let accepted: usize = senders.into_iter().map(|t| t.join().unwrap()).sum();
        assert_eq!(accepted, 1, "capacity one accepts exactly one sender");
        assert_eq!(
            ledger.global_usage(),
            5,
            "the refused sender kept its quota"
        );
    });
}
