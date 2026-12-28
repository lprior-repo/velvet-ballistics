#[path = "../../crates/vb_runtime/src/shard/helpers/failure_route.rs"]
mod failure_route;
#[path = "../../crates/vb_core/src/action/retry.rs"]
mod retry;

use failure_route::Route;
use vstd::prelude::*;

verus! {

/// One action that fails every time it runs, with a limit on its attempts.
/// `transient[i]` says whether failure `i` may be repeated at all. The action
/// runs `limit` times at most, and then its failure goes to the handler if the
/// step has one and ends the run if it has none, never to both or to neither.
fn fail_on(transient: &[bool], limit: u16, handled: bool) -> (out: (u64, Option<bool>))
    requires limit > 0,
    ensures
        out.0 <= limit,
        out.1 matches Some(to_handler) ==> to_handler == handled,
        transient@.len() >= limit ==> out.1 is Some,
        out.1 is Some && out.0 < limit ==> !transient@[out.0 - 1],
{
    let mut attempt: u16 = 1;
    let mut calls: u64 = 0;
    let mut i: usize = 0;
    while i < transient.len()
        invariant
            i <= transient@.len(), calls == i, attempt == calls + 1, attempt <= limit,
            forall|k: int| 0 <= k < i ==> #[trigger] transient@[k],
        decreases transient@.len() - i,
    {
        calls += 1;
        let next = if transient[i] { retry::next_attempt(attempt, attempt, limit) } else { None };
        match failure_route::route(next, handled) {
            Route::Again(following) => { attempt = following; },
            Route::Handler => { return (calls, Some(true)); },
            Route::RunFails => { return (calls, Some(false)); },
        }
        i += 1;
    }
    (calls, None)
}

/// A retry always moves on: no failure sends an action back to an attempt that
/// already ran, so a late result of the old attempt cannot be taken for the new one.
fn no_attempt_runs_twice(recorded: u16, ticket: u16, limit: u16, handled: bool) -> (out: Option<u16>)
    ensures out matches Some(following) ==> following > ticket && following > recorded && following <= limit,
{
    match failure_route::route(retry::next_attempt(recorded, ticket, limit), handled) {
        Route::Again(following) => Some(following),
        _ => None,
    }
}

}
