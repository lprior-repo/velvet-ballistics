#[path = "../../crates/vb_runtime/src/shard/delivery.rs"]
mod delivery;

use delivery::Settlement;
use vstd::prelude::*;

verus! {

pub struct Delivery {
    pub failed: bool,
    pub refusal: bool,
    pub before: u64,
    pub after: u64,
}

pub open spec fn harmless(d: Delivery) -> bool {
    !d.failed || (d.refusal && d.before == d.after)
}

/// Any number of accepted commands may be refused without stopping the shard,
/// as long as each refusal left the journal alone.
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
        match delivery::settle(d.failed, d.refusal, d.before, d.after) {
            Settlement::Applied | Settlement::Refused => { i += 1; },
            Settlement::Stop => {
                assert(!harmless(queue@[i as int]));
                return false;
            },
        }
    }
    true
}

/// A refusal that already wrote something is never dropped silently.
pub fn torn_refusal_stops(before: u64, after: u64)
    requires before != after,
{
    let out = delivery::settle(true, true, before, after);
    assert(out == Settlement::Stop);
}

}
