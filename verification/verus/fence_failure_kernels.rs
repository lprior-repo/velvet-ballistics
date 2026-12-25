#[path = "../../crates/vb_runtime/src/shard/fencing_kernel.rs"]
mod fencing_kernel;

#[path = "../../crates/vb_runtime/src/shard/failure_kernel.rs"]
mod failure_kernel;

use vstd::prelude::*;

verus! {

pub fn next_fence_is_strictly_larger(highest: u64) -> (out: Option<u64>)
    ensures
        match out {
            Some(next) => next > highest,
            None => highest == 0xFFFF_FFFF_FFFF_FFFFu64,
        },
{
    fencing_kernel::next_fence(highest)
}

pub fn enforced_over_budget_is_refused() -> (out: bool)
    ensures
        out,
{
    failure_kernel::budget_refuses(true, true)
}

pub fn over_budget_never_commits(encoded: bool) -> (out: bool)
    ensures
        !out,
{
    let refused = failure_kernel::budget_refuses(true, true);
    failure_kernel::checkpoint_commits(refused, encoded)
}

pub fn unbudgeted_encoded_checkpoint_commits(enforced: bool, over_budget: bool) -> (out: bool)
    ensures
        out == (!(enforced && over_budget)),
{
    let refused = failure_kernel::budget_refuses(enforced, over_budget);
    failure_kernel::checkpoint_commits(refused, true)
}

}
