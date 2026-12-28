#[path = "../../crates/vb_runtime/src/primitives/iteration_bounds.rs"]
mod iteration_bounds;
use vstd::prelude::*;

verus! {

// At any restart cursor, successful probes cover exactly the remaining suffix.
// The cursor need not be valid: a restart past the end cannot yield an item.
fn suffix(count: usize, limit: usize, start: usize) -> (out: Option<Vec<usize>>)
    ensures match out {
        None => count > limit,
        Some(indices) => {
            &&& count <= limit
            &&& indices@.len() == (if start < count { count - start } else { 0int })
            &&& forall|k: int| 0 <= k < indices@.len() ==>
                #[trigger] indices@[k] == start + k && indices@[k] < limit
        }
    },
{
    if !iteration_bounds::admits(count, limit) { return None; }
    let mut indices = Vec::<usize>::new();
    let mut cursor = start;
    while iteration_bounds::has_item(cursor, count)
        invariant
            count <= limit,
            cursor == start + indices@.len(),
            cursor <= count || cursor == start,
            forall|k: int| 0 <= k < indices@.len() ==>
                #[trigger] indices@[k] == start + k && indices@[k] < limit,
        decreases count - cursor,
    {
        indices.push(cursor);
        cursor += 1;
    }
    Some(indices)
}
}
