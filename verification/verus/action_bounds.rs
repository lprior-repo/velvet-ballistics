#[path = "../../crates/vb_core/src/action/action_bounds.rs"]
mod action_bounds;
use vstd::prelude::*;
verus! {

// Successful completions in a batch cannot consume more steps than remain.
type Completion = (u16, u16, u32, u32);
spec fn fits(row: Completion, slots: u16, steps: u16, limit: u32) -> bool {
    row.0 < slots && row.1 < steps && row.2 == row.3 && row.2 <= limit
}
fn batch(rows: &Vec<Completion>, slots: u16, steps: u16, limit: u32, prior: u64) -> (n: usize)
    ensures
        n <= rows@.len(), prior + n <= u64::MAX,
        forall|k: int| 0 <= k < n ==> fits(#[trigger] rows@[k], slots, steps, limit),
        n < rows@.len() ==> prior + n == u64::MAX || !fits(rows@[n as int], slots, steps, limit),
{
    let mut used = prior;
    let mut n = 0usize;
    while n < rows.len()
        invariant n <= rows@.len(), used == prior + n,
            forall|k: int| 0 <= k < n ==> fits(#[trigger] rows@[k], slots, steps, limit),
        decreases rows.len() - n,
    {
        let (slot, next, actual, claim) = rows[n];
        if !action_bounds::declared(slots) || !action_bounds::addressable(slot, slots)
            || !action_bounds::addressable(next, steps) || !action_bounds::reported(actual, claim)
            || !action_bounds::payload(actual, limit) || !action_bounds::incrementable(used, u64::MAX) {
            return n;
        }
        used += 1;
        n += 1;
    }
    n
}

}
