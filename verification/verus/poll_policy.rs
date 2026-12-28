#[path = "../../crates/vb_ipc/src/server/poll_policy.rs"]
mod poll_policy;

use poll_policy::Mode;
use vstd::prelude::*;
verus! {

/// The minimum is attained, not merely a lower bound. Only an unbounded
/// request with no clients can wait indefinitely.
fn earliest(requested: Option<u128>, clients: &[u128]) -> (out: Option<u128>)
    ensures
        (out is None) == (requested is None && clients.len() == 0),
        requested is Some ==> out->0 <= requested->0,
        forall|j: int| 0 <= j < clients.len() ==> out->0 <= #[trigger] clients@[j],
        out == requested || exists|j: int| 0 <= j < clients.len() && out == Some(#[trigger] clients@[j]),
{
    let mut best = requested;
    let mut i = 0usize;
    while i < clients.len()
        invariant
            i <= clients.len(),
            (best is None) == (requested is None && i == 0),
            requested is Some ==> best->0 <= requested->0,
            forall|j: int| 0 <= j < i ==> best->0 <= #[trigger] clients@[j],
            best == requested || exists|j: int| 0 <= j < i && best == Some(#[trigger] clients@[j]),
        decreases clients.len() - i,
    {
        let next = clients[i];
        if poll_policy::replace(best, next) {
            best = Some(next);
            assert(best == Some(clients@[i as int]));
        }
        i += 1;
    }
    best
}

fn turn(ready: bool, deferred: bool, requested: Option<u128>, retry: u128, clients: &[u128]) -> (out: Option<u128>)
    ensures
        ready ==> out == Some(0u128),
        deferred ==> out is Some && out->0 <= retry,
        requested is Some ==> out is Some && out->0 <= requested->0,
        forall|j: int| 0 <= j < clients.len() ==> out is Some && out->0 <= #[trigger] clients@[j],
{
    match poll_policy::mode(ready, deferred) {
        Mode::Immediate => Some(0),
        Mode::Wait => earliest(requested, clients),
        Mode::Retry => {
            let cap = if poll_policy::replace(requested, retry) { Some(retry) } else { requested };
            earliest(cap, clients)
        }
    }
}
}
