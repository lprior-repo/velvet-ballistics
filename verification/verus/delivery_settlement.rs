#[path = "../../crates/vb_runtime/src/shard/delivery.rs"]
mod delivery;

use delivery::{CancelRequest, Settlement};
use vstd::prelude::*;

verus! {

pub struct Delivery {
    pub failed: bool,
    pub refusal: bool,
    pub before: u64,
    pub after: u64,
    pub ended: bool,
}

/// The journal holds nothing of the command, or all of the end of its run.
pub open spec fn harmless(d: Delivery) -> bool {
    !d.failed || (d.refusal && (d.before == d.after || d.ended))
}

/// Any number of accepted commands may be refused without stopping the shard,
/// as long as each refusal left the journal alone or ended its run.
pub fn drain(queue: &[Delivery]) -> (serving: bool)
    ensures serving == (forall|i: int| 0 <= i < queue@.len() ==> harmless(#[trigger] queue@[i])),
{
    let mut i: usize = 0;
    while i < queue.len()
        invariant
            i <= queue@.len(),
            forall|j: int| 0 <= j < i ==> harmless(#[trigger] queue@[j]),
        decreases queue@.len() - i,
    {
        let d = &queue[i];
        match delivery::settle(d.failed, d.refusal, d.before, d.after, d.ended) {
            Settlement::Applied | Settlement::Refused | Settlement::RunEnded => { i += 1; },
            Settlement::Stop => {
                assert(!harmless(queue@[i as int]));
                return false;
            },
        }
    }
    true
}

/// A refusal that already wrote something for a run that goes on is never dropped.
pub fn torn_refusal_stops(before: u64, after: u64)
    requires before != after,
{
    let out = delivery::settle(true, true, before, after, false);
    assert(out == Settlement::Stop);
}

/// Requests for one run whose submission is not queued. Once it is over, or when
/// nobody knows it, no number of requests adds a command to the queue.
pub fn cancel_flood(live: bool, over: bool, requests: u64) -> (queued: u64)
    ensures
        !live ==> queued == 0,
        live ==> queued == requests,
{
    let mut queued = 0u64;
    let mut asked = 0u64;
    while asked < requests
        invariant
            asked <= requests,
            !live ==> queued == 0,
            live ==> queued == asked,
        decreases requests - asked,
    {
        match delivery::cancel_request(live, false, over) {
            CancelRequest::Queue => { queued += 1; },
            CancelRequest::AlreadyOver | CancelRequest::Unknown => {},
        }
        asked += 1;
    }
    queued
}

}
