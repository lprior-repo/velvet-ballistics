#[path = "../../crates/vb_runtime/src/runtime/retry_recovery/checkpoint_place.rs"]
mod checkpoint_place;

use checkpoint_place::{Claim, Place, Record};
use vstd::prelude::*;

verus! {

pub enum Event {
    /// A row of the run is written.
    Write,
    /// Somebody asks to start a retry with a checkpoint: the row before it, its
    /// attempt and its next row, then the place and the attempt in the journal
    /// and the attempt that failed.
    Ask(u64, u16, u64, u64, u16, Option<u16>),
}

/// The journal of one run under any requests, repeated or late. A retry that
/// starts writes its first row, so the checkpoint is spent: every checkpoint
/// starts one retry at most, and later retries stand later in the journal.
fn serve(events: &[Event], first: u64) -> (out: Ghost<Seq<u64>>)
    ensures
        forall|i: int, j: int| 0 <= i < j < out@.len() ==> #[trigger] out@[i] < #[trigger] out@[j],
{
    let ghost mut started: Seq<u64> = Seq::empty();
    let mut head = first;
    let mut i: usize = 0;
    while i < events.len()
        invariant
            i <= events@.len(),
            forall|k: int| 0 <= k < started.len() ==> #[trigger] started[k] < head,
            forall|j: int, k: int| 0 <= j < k < started.len()
                ==> #[trigger] started[j] < #[trigger] started[k],
        decreases events@.len() - i,
    {
        match &events[i] {
            Event::Write => {
                if let Some(next) = head.checked_add(1) {
                    head = next;
                }
            },
            Event::Ask(prior, attempt, next, at, recorded, failed) => {
                let claim = Claim { prior: *prior, attempt: *attempt };
                let record = Record {
                    same_run: true, attempt: *recorded, at: *at, head: Some(head), failed: *failed,
                };
                if let Place::Stands = checkpoint_place::judge(claim, record, *next) {
                    assert(*at == head && *next == head + 1);
                    proof { started = started.push(*at); }
                    head = *next;
                }
            },
        }
        i += 1;
    }
    Ghost(started)
}

/// The checkpoints of a whole journal, each with the attempt that failed before
/// it, which is the one that the checkpoint before started. The last attempt is
/// the number of retries and one, so none was skipped or used twice.
fn read(checkpoints: &[(u64, u16)], head: u64) -> (out: Option<u16>)
    ensures out matches Some(last) ==> last == checkpoints@.len() + 1,
{
    let mut running: u16 = 1;
    let mut i: usize = 0;
    while i < checkpoints.len()
        invariant i <= checkpoints@.len(), running == i + 1,
        decreases checkpoints@.len() - i,
    {
        let (prior, attempt) = checkpoints[i];
        if prior == u64::MAX {
            return None;
        }
        let record = Record {
            same_run: true, attempt, at: prior + 1, head: Some(head), failed: Some(running),
        };
        match checkpoint_place::belongs(Claim { prior, attempt }, record) {
            Place::Stands => { running = attempt; },
            _ => { return None; },
        }
        i += 1;
    }
    Some(running)
}

/// Whatever starts a retry now is read as its checkpoint after any restart.
fn a_started_retry_stays_readable(claim: Claim, record: Record, next: u64) -> (out: bool)
    ensures out,
{
    !matches!(checkpoint_place::judge(claim, record, next), Place::Stands)
        || matches!(checkpoint_place::belongs(claim, record), Place::Stands)
}

}
