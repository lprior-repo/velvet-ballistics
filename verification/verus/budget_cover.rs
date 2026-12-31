// Only the Verus loop invariants use expression attributes.
#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../crates/vb_runtime/src/recovery/full/admission/budget_cover.rs"]
mod budget_cover;

use budget_cover::Limits;
use vstd::prelude::*;

verus! {

/// What the owner of the run was promised at its admission.
spec fn fits(recorded: Limits, plan: Limits) -> bool {
    &&& 0 < recorded.run_time <= plan.run_time
    &&& forall|i: int| 0 <= i < 27 ==> #[trigger] plan.counted[i] <= recorded.counted[i]
}

/// One limit that is too small stops the run, whatever the other limits say.
fn one_short_limit_stops(recorded: &Limits, plan: &Limits, short: Ghost<int>)
    requires 0 <= short@ < 27, plan.counted[short@] > recorded.counted[short@],
{
    let verdict = budget_cover::judge(recorded, plan);
    assert(verdict is Err);
}

/// A run that is recovered again and again, each time by a plan that may need
/// something else. It goes on exactly while every plan so far fits the one
/// budget that its admission recorded.
fn recover(recorded: &Limits, plans: &[Limits]) -> (goes_on: bool)
    ensures goes_on == (forall|p: int| 0 <= p < plans@.len() ==> #[trigger] fits(*recorded, plans@[p])),
{
    let mut at: usize = 0;
    while at < plans.len()
        invariant
            at <= plans@.len(),
            forall|p: int| 0 <= p < at ==> #[trigger] fits(*recorded, plans@[p]),
        decreases plans@.len() - at,
    {
        if budget_cover::judge(recorded, &plans[at]).is_err() {
            assert(!fits(*recorded, plans@[at as int]));
            return false;
        }
        at += 1;
    }
    true
}

}
