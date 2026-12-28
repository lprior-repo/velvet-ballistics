#[path = "../../crates/vb_storage/src/recovery/hydrate/tail_kernel.rs"]
mod tail_kernel;

use tail_kernel::TailRow;
use vstd::prelude::*;

verus! {

/// Reads the rows after a snapshot. They are accepted exactly when they
/// continue it one by one, so no row is applied twice and none is skipped.
fn follows(snapshot: u64, rows: &[u64]) -> (out: bool)
    ensures out == forall|i: int| 0 <= i < rows@.len() ==>
        #[trigger] rows@[i] == snapshot + 1 + i && rows@[i] < u64::MAX,
{
    let mut previous = snapshot;
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            i <= rows@.len(), previous == snapshot + i,
            forall|k: int| 0 <= k < i ==> #[trigger] rows@[k] == snapshot + 1 + k && rows@[k] < u64::MAX,
        decreases rows@.len() - i,
    {
        match tail_kernel::tail_row(snapshot, previous, rows[i]) {
            TailRow::Next => previous = rows[i],
            _ => {
                assert(!(rows@[i as int] == snapshot + 1 + i && rows@[i as int] < u64::MAX));
                return false;
            },
        }
        i += 1;
    }
    true
}

}
