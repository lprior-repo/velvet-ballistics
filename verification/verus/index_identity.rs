#[path = "../../crates/vb_storage/src/index_identity.rs"]
mod index_identity;

use index_identity::Identity;
use vstd::prelude::*;

verus! {

/// Each tuple holds a row owner, a decoded field and the requested field.
/// A scan of heterogeneous secondary indexes never returns an inconsistent
/// prefix, and the first disagreement cannot be masked by later matches.
fn consistent_prefix(run: u64, rows: &[(u64, u64, u64)]) -> (cut: usize)
    ensures
        cut <= rows@.len(),
        forall|i: int| 0 <= i < cut ==> {
            let row = #[trigger] rows@[i];
            row.0 == run && row.1 == row.2
        },
        cut < rows@.len() ==> {
            let bad = rows@[cut as int];
            bad.0 != run || bad.1 != bad.2
        },
{
    let mut i = 0usize;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            forall|k: int| 0 <= k < i ==> {
                let row = #[trigger] rows@[k];
                row.0 == run && row.1 == row.2
            },
        decreases rows@.len() - i,
    {
        let (owner, actual, expected) = rows[i];
        if !matches!(index_identity::identify(owner, run, actual, expected), Identity::Exact) {
            return i;
        }
        i += 1;
    }
    i
}

}
