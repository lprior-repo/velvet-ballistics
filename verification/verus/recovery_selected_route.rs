#[path = "../../crates/vb_storage/src/recovery/replay/owned_for_each/supported_route/selected_route.rs"]
mod selected_route;

use selected_route::Root;
use vstd::prelude::*;

verus! {

// Rows project to (scheduled, attempt, resolved Do node, optional delay).
type Row = (bool, u16, bool, Option<u64>);

spec fn qualifies(row: Row) -> bool {
    row.0 && row.1 > 1 && row.2 && row.3 == Some(0u64)
}

fn retry_exists(eligibility: Option<bool>, rows: &[Row]) -> (out: bool)
    ensures out == (eligibility == Some(false) && exists|i: int|
        0 <= i < rows@.len() && qualifies(#[trigger] rows@[i])),
{
    if !selected_route::selected(eligibility) {
        return false;
    }
    let mut i = 0usize;
    while i < rows.len()
        invariant
            eligibility == Some(false),
            i <= rows@.len(),
            forall|k: int| 0 <= k < i ==> !qualifies(#[trigger] rows@[k]),
        decreases rows.len() - i,
    {
        let row = rows[i];
        if row.0 && selected_route::retry(row.1) && selected_route::immediate(row.2, row.3) {
            assert(qualifies(rows@[i as int]));
            assert(exists|k: int| 0 <= k < rows@.len() && qualifies(#[trigger] rows@[k]));
            return true;
        }
        i += 1;
    }
    false
}

spec fn reconstructible(root: Root) -> bool {
    root == Root::Scalar || root == Root::Symbol(true)
}

fn roots_need_checkpoint(roots: &[Root]) -> (out: bool)
    ensures !out == (forall|i: int| 0 <= i < roots@.len() ==> reconstructible(#[trigger] roots@[i])),
{
    let mut i = 0usize;
    while i < roots.len()
        invariant
            i <= roots@.len(),
            forall|k: int| 0 <= k < i ==> reconstructible(#[trigger] roots@[k]),
        decreases roots.len() - i,
    {
        if selected_route::checkpoint(roots[i]) {
            assert(!reconstructible(roots@[i as int]));
            return true;
        }
        i += 1;
    }
    false
}

} // verus!
