#[path = "../../crates/vb_runtime/src/recovery/full/boundary_range.rs"]
mod boundary_range;

use vstd::prelude::*;

verus! {
fn check(prior: bool, row: Option<u64>, first: u64, last: u64) -> (out: bool)
    ensures
        prior ==> out,
        row.is_none() ==> out == prior,
        row.is_some() && first > last ==> out,
        row.is_some() && !out ==> first <= row.unwrap() <= last,
        !prior && first <= last && (row == Some(first) || row == Some(last)) ==> !out,
{
    boundary_range::blocked(prior, row, first, last)
}
}
