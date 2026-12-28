#[path = "../../crates/vb_core/src/engine/signals/budget.rs"]
mod budget;

use vstd::prelude::*;

verus! {

pub open spec fn min(a: int, b: int) -> int {
    if a < b { a } else { b }
}

pub fn bounded_drive(requested: u64, limit: u64, steps: u64) -> (rest: u64)
    ensures
        rest <= limit,
        rest <= requested,
        rest as int == if steps >= min(requested as int, limit as int) { 0int }
            else { min(requested as int, limit as int) - steps },
{
    let mut remaining = budget::capped(requested, limit);
    let mut taken = 0u64;
    while taken < steps
        invariant
            remaining <= limit,
            taken <= steps,
            remaining + taken == min(requested as int, limit as int),
        decreases steps - taken,
    {
        match budget::take(&mut remaining, limit) {
            Some(true) => { taken += 1; },
            Some(false) => { return remaining; },
            None => { assert(false); },
        }
    }
    remaining
}

pub fn refused_preserves_state(current: u64, limit: u64) -> (out: (Option<bool>, u64))
    requires current == 0 || current > limit,
    ensures
        out.1 == current,
        out.0 == (if current == 0 { Some(false) } else { None }),
{
    let mut remaining = current;
    let result = budget::take(&mut remaining, limit);
    (result, remaining)
}

// A turn that pays for each step and for the work inside it ends within its
// budget, and every step after the first was paid for in full before it began.
pub fn charged_drive(limit: u64, work: &Vec<u64>) -> (out: (u64, usize))
    ensures
        out.0 <= limit,
        out.1 <= work.len(),
        out.1 <= limit,
        limit > 0 && work.len() > 0 ==> out.1 > 0,
{
    let mut remaining = limit;
    let mut taken = 0usize;
    while taken < work.len()
        invariant
            taken <= work.len(),
            remaining + taken <= limit,
            taken == 0 ==> remaining == limit,
        decreases work.len() - taken,
    {
        match budget::take(&mut remaining, limit) {
            Some(true) => {
                remaining = budget::after_work(remaining, work[taken]);
                taken += 1;
            },
            _ => { return (remaining, taken); },
        }
    }
    (remaining, taken)
}

}
