#[path = "../../crates/vb_storage/src/recovery/replay/core/full/terminal/ending.rs"]
mod ending;

use vstd::prelude::*;

verus! {

spec fn matches_row(row: (bool, Option<u16>), current: u16) -> bool {
    row.0 && (row.1 == Some(current) || (row.1.is_none() && current == 1))
}

// A reverse search must not let an older attempt hide the current ending.
fn latest(rows: &[(bool, Option<u16>)], current: u16) -> (index: Option<usize>)
    ensures
        match index {
            None => forall|i: int| 0 <= i < rows@.len() ==> !matches_row(#[trigger] rows@[i], current),
            Some(k) => k < rows@.len() && matches_row(rows@[k as int], current)
                && forall|i: int| k < i < rows@.len() ==> !matches_row(#[trigger] rows@[i], current),
        },
{
    let mut k = rows.len();
    while k > 0
        invariant
            k <= rows@.len(),
            forall|i: int| k <= i < rows@.len() ==> !matches_row(#[trigger] rows@[i], current),
        decreases k,
    {
        k -= 1;
        let row = rows[k];
        if ending::eligible(row.0, row.1, current) {
            return Some(k);
        }
    }
    None
}

} // verus!
