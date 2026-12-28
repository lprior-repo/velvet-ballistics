#[path = "../../crates/vb_runtime/src/primitives/collect/transport_guard.rs"]
mod transport_guard;
use vstd::prelude::*;
verus! {
// A clear entry table alone cannot start the safe suffix. Retained
// lineage (even after finalization) moves its boundary forward too.
fn clear_suffix(observations: &Vec<(bool, bool)>) -> (start: usize)
    ensures
        start <= observations@.len(),
        forall|i: int| start <= i < observations@.len() ==> #[trigger] observations@[i] == (true, true),
        start > 0 ==> observations@[start - 1] != (true, true),
{
    let mut i = observations.len();
    while i > 0
        invariant
            i <= observations@.len(),
            forall|j: int| i <= j < observations@.len() ==> #[trigger] observations@[j] == (true, true),
        decreases i,
    {
        let (entries_empty, lineages_empty) = observations[i - 1];
        if !transport_guard::clear(entries_empty, lineages_empty) {
            return i;
        }
        i -= 1;
    }
    i
}
}
