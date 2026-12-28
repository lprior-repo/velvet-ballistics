#[path = "../../crates/vb_runtime/src/primitives/branch_bounds.rs"]
mod branch_bounds;
use vstd::prelude::*;
verus! {

// On a nonempty completed group, materialize the ordinal of each previous
// result. Join contributes just the last ordinal, unless it aliases the list.
fn accumulated(count: u16, output: u16, accumulator: u16) -> (results: Vec<u16>)
    requires count > 0,
    ensures results@.len() == (if output == accumulator { count - 1 } else { count as int }),
        forall|k: int| 0 <= k < results@.len() ==> #[trigger] results@[k] == k,
{
    let mut results = Vec::new();
    let mut i = 0u16;
    while branch_bounds::valid(i, count)
        invariant i <= count, count > 0,
            results@.len() == (if i == 0 { 0int } else { i - 1 }),
            forall|k: int| 0 <= k < results@.len() ==> #[trigger] results@[k] == k,
        decreases count - i,
    {
        if branch_bounds::has_previous(i) { results.push(i - 1); }
        i += 1;
    }
    if branch_bounds::append_last(true, output, accumulator) { results.push(count - 1); }
    results
}

}
