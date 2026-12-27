#[path = "../../crates/vb_runtime/src/recovery/accounting/origin_kernel.rs"]
mod origin_kernel;

use origin_kernel::{Prefix, PrefixRow};
use vstd::prelude::*;

verus! {

spec fn is_origin(row: PrefixRow) -> bool {
    row is Origin
}

/// Reads the rows behind an admission. An accepted journal names the start of
/// the budget exactly when the run has one, once, and before any work, so a
/// restart cannot give a run a fresh lifetime.
fn read(rows: &[(PrefixRow, Option<u64>)], budgeted: bool) -> (out: Option<Option<usize>>)
    ensures match out {
        Some(Some(place)) => budgeted && place < rows@.len() && is_origin(rows@[place as int].0)
            && rows@[place as int].1 == Some((place + 2) as u64)
            && (forall|k: int| 0 <= k < rows@.len() && k != place
                ==> !is_origin((#[trigger] rows@[k]).0))
            && forall|k: int| 0 <= k < place ==> !((#[trigger] rows@[k]).0 is Work),
        Some(None) => !budgeted
            && forall|k: int| 0 <= k < rows@.len() ==> !is_origin((#[trigger] rows@[k]).0),
        None => true,
    },
{
    let mut at = origin_kernel::after_admission();
    let mut place: Option<usize> = None;
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            at.origin == (place is Some),
            !at.closed && !at.origin ==> at.next_seq == i + 2,
            !at.closed ==> forall|k: int| 0 <= k < i ==> !((#[trigger] rows@[k]).0 is Work),
            place is None ==> forall|k: int| 0 <= k < i ==> !is_origin((#[trigger] rows@[k]).0),
            place matches Some(p) ==> budgeted && p < i && is_origin(rows@[p as int].0)
                && rows@[p as int].1 == Some((p + 2) as u64)
                && (forall|k: int| 0 <= k < i && k != p ==> !is_origin((#[trigger] rows@[k]).0))
                && forall|k: int| 0 <= k < p ==> !((#[trigger] rows@[k]).0 is Work),
        decreases rows@.len() - i,
    {
        let (row, seq) = rows[i];
        match origin_kernel::follow(at, row, seq, budgeted) {
            Some(next) => {
                if next.origin && !at.origin {
                    place = Some(i);
                }
                at = next;
            },
            None => return None,
        }
        i += 1;
    }
    if origin_kernel::complete(at, budgeted) { Some(place) } else { None }
}

}
