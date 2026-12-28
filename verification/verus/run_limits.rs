#[path = "../../crates/vb_runtime/src/shard/run_limits.rs"]
mod run_limits;

use vstd::prelude::*;

verus! {

/// All dimensions of a run at once: it goes on exactly when none is overdrawn.
fn may_go_on(used: &[u64], limits: &[u64]) -> (out: bool)
    requires used@.len() == limits@.len(),
    ensures out == forall|i: int| 0 <= i < used@.len() ==> #[trigger] used@[i] <= limits@[i],
{
    let mut i: usize = 0;
    while i < used.len()
        invariant
            i <= used@.len(), used@.len() == limits@.len(),
            forall|k: int| 0 <= k < i ==> #[trigger] used@[k] <= limits@[k],
        decreases used@.len() - i,
    {
        if !run_limits::within(used[i], limits[i]) {
            assert(used@[i as int] > limits@[i as int]);
            return false;
        }
        i += 1;
    }
    true
}

/// With `retries` retries an action runs `retries + 1` times and no more.
fn attempts_allowed(retries: u16) -> (last: u16)
    requires retries < u16::MAX,
    ensures last == retries + 1,
{
    let mut last: u16 = 0;
    while last < u16::MAX && run_limits::retries_within(last + 1, retries)
        invariant last <= retries + 1, retries < u16::MAX,
        ensures last == retries + 1,
        decreases u16::MAX - last,
    {
        last += 1;
    }
    last
}


/// Ticks one after another. Whatever each tick is allowed, the run never makes
/// more transitions than its budget.
fn run(ticks: &[u64], limit: u64) -> (executed: u64)
    ensures executed <= limit,
{
    let mut executed: u64 = 0;
    let mut i: usize = 0;
    while i < ticks.len()
        invariant i <= ticks@.len(), executed <= limit,
        decreases ticks@.len() - i,
    {
        match run_limits::steps_for_tick(limit, executed, ticks[i]) {
            Some(steps) => executed = executed + steps,
            None => {
                assert(executed == limit);
                return executed;
            },
        }
        i += 1;
    }
    executed
}

}
