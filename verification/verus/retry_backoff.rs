#[path = "../../crates/vb_runtime/src/engine/retry_math/backoff.rs"]
mod backoff;

use backoff::Tries;
use vstd::prelude::*;

verus! {

/// The delay before attempt `attempt + 1`, as `delay_after_valid_attempt` folds
/// it. It never falls and never passes the longest interval.
fn delay(base: u64, most: u64, attempt: u16) -> (out: u64)
    ensures
        out <= most,
        base <= most ==> out >= base,
{
    let mut delay = if base < most { base } else { most };
    let ghost first = delay;
    let mut n: u16 = 1;
    while n < attempt
        invariant delay <= most, delay >= first, base <= most ==> first == base,
        decreases attempt - n,
    {
        delay = backoff::doubled(delay, most);
        n += 1;
    }
    delay
}

/// Walks a retry policy from its first attempt. It makes exactly `most`
/// attempts, numbers them one by one, and every cursor on the way is valid.
fn walk(most: u16) -> (made: u16)
    requires most > 0,
    ensures made == most,
{
    let mut attempt: u16 = 1;
    let mut left = most;
    loop
        invariant 1 <= attempt, 1 <= left, attempt + left == most + 1,
        ensures attempt == most,
        decreases left,
    {
        let judged = backoff::tries(attempt, left, most);
        assert(judged == Tries::Valid);
        match backoff::next_try(attempt, left) {
            Some((next, rest)) => { attempt = next; left = rest; },
            None => break,
        }
    }
    attempt
}

}
