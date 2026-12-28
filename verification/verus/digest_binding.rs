#[path = "../../crates/vb_storage/src/digest_binding.rs"]
mod digest_binding;

use vstd::prelude::*;

verus! {

struct Row {
    complete: bool,
    source: bool,
    declared: bool,
    evidence: bool,
    computed: bool,
}

spec fn eligible(r: Row) -> bool {
    r.complete && r.source && r.declared && r.evidence && r.computed
}

/// For an arbitrary decoded prefix, lookup selects the first complete,
/// digest-bound artifact within the cap. Raw IR acceptance is not sufficient.
fn first(rows: Vec<Row>, limit: usize) -> (cut: usize)
    ensures
        cut <= limit && cut <= rows@.len(),
        forall|j: int| 0 <= j < cut ==> !eligible(#[trigger] rows@[j]),
        cut < limit && cut < rows@.len() ==> eligible(rows@[cut as int]),
{
    let mut i = 0usize;
    while i < rows.len()
        invariant
            i <= limit && i <= rows@.len(),
            forall|j: int| 0 <= j < i ==> !eligible(#[trigger] rows@[j]),
        decreases rows@.len() - i,
    {
        if !digest_binding::may_scan(i, limit) {
            return i;
        }
        let r = &rows[i];
        if digest_binding::candidate(r.complete, r.source, r.declared, r.evidence)
            && r.computed {
            let direct = digest_binding::bound_artifact(r.computed, r.declared, r.evidence);
            assert(direct);
            return i;
        }
        i += 1;
    }
    i
}

}
