#[path = "../../crates/vb_storage/src/inputs/retained_identity.rs"]
mod retained_identity;

use retained_identity::{Read, Verdict};
use vstd::prelude::*;

verus! {

/// Recovery never widens the set of eligible runs or artifacts. Across an
/// arbitrary series of reads the only additional records it can allow are
/// those missing the source witness required by direct reads.
fn compare(rows: &[(u64, bool, bool)], run: u64) -> (first_extra: usize)
    ensures
        first_extra <= rows@.len(),
        forall|k: int| 0 <= k < first_extra ==> {
            let r = #[trigger] rows@[k];
            r.0 != run || !r.1 || r.2
        },
        first_extra < rows@.len() ==> {
            let r = rows@[first_extra as int];
            r.0 == run && r.1 && !r.2
        },
{
    let mut i = 0usize;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            forall|k: int| 0 <= k < i ==> {
                let r = #[trigger] rows@[k];
                r.0 != run || !r.1 || r.2
            },
        decreases rows@.len() - i,
    {
        let (owner, artifact, source) = rows[i];
        let direct = retained_identity::retained(owner, run, artifact, Read::Direct(source));
        let recovery = retained_identity::retained(owner, run, artifact, Read::Recovery);
        let admitted = retained_identity::retained(owner, run, artifact, Read::Admitted);
        assert((recovery is Matched) == (admitted is Matched));
        assert(direct is Matched ==> recovery is Matched);
        if matches!(recovery, Verdict::Matched) && !matches!(direct, Verdict::Matched) {
            return i;
        }
        i += 1;
    }
    i
}

}
