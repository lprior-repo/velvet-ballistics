#[path = "../../crates/vb_ipc/src/bounded/limits.rs"]
mod limits;

use vstd::prelude::*;

verus! {

fn admission(actual: usize, limit: usize) -> (out: Result<(), (usize, usize)>)
    ensures
        out.is_ok() <==> actual <= limit,
        out.is_err() ==> out == Err::<(), (usize, usize)>((actual, limit)),
{
    limits::check(actual, limit)
}

fn increasing_limit(actual: usize, small: usize, large: usize)
    requires small <= large,
{
    let before = limits::check(actual, small);
    let after = limits::check(actual, large);
    assert(before.is_ok() ==> after.is_ok());
    assert(after.is_err() ==> before == Err::<(), (usize, usize)>((actual, small)));
}

}
