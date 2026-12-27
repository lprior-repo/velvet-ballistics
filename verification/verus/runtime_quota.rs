#[path = "../../crates/vb_runtime/src/quota/account.rs"]
mod account;

use account::Reserve;
use vstd::prelude::*;

verus! {

pub enum Request {
    Reserve(u64),
    Release(u64),
    SetLimit(u64),
}

/// One counted resource under any list of requests. What is in use is always
/// exactly what was taken and not given back, and it never passes the limit.
fn serve(requests: &[Request], limit: u64) -> (out: (u64, u64, Ghost<int>, Ghost<int>))
    ensures
        out.0 <= out.1,
        out.0 == out.2@ - out.3@,
{
    let mut used: u64 = 0;
    let mut limit = limit;
    let ghost mut taken: int = 0;
    let ghost mut returned: int = 0;
    let mut i: usize = 0;
    while i < requests.len()
        invariant i <= requests@.len(), used <= limit, used == taken - returned,
        decreases requests@.len() - i,
    {
        match &requests[i] {
            Request::Reserve(cost) => match account::reserve(used, *cost, limit) {
                Reserve::Taken(total) => { used = total; proof { taken = taken + *cost; } },
                Reserve::Over(_) => {},
            },
            Request::Release(cost) => match account::release(used, *cost) {
                Some(rest) => { used = rest; proof { returned = returned + *cost; } },
                None => {},
            },
            Request::SetLimit(wanted) => {
                if account::limit_holds(used, *wanted) { limit = *wanted; }
            },
        }
        i += 1;
    }
    (used, limit, Ghost(taken), Ghost(returned))
}

/// A reservation that fits is never refused.
fn no_false_refusal(used: u64, cost: u64, limit: u64)
    requires used + cost <= limit,
{
    let out = account::reserve(used, cost, limit);
    assert(out == Reserve::Taken((used + cost) as u64));
}

}
