#[path = "../../crates/vb_storage/src/digest_binding.rs"]
mod digest_binding;

use vstd::prelude::*;

verus! {

struct Row {
    seq: u64,
    complete: bool,
    source: bool,
    declared: bool,
    evidence: bool,
    computed: bool,
}

spec fn eligible(r: Row) -> bool {
    r.complete && r.source && r.declared && r.evidence && r.computed
}

/// Among equally fitting decoded records the greatest eligible sequence wins.
fn newest(rows: Vec<Row>) -> (best: Option<u64>)
    ensures
        forall|j: int| 0 <= j < rows@.len() && eligible(#[trigger] rows@[j]) ==>
            best.is_some() && rows@[j].seq <= best.unwrap(),
        best.is_some() ==> exists|j: int| 0 <= j < rows@.len() && eligible(#[trigger] rows@[j]) && rows@[j].seq == best.unwrap(),
{
    let mut best: Option<u64> = None;
    let mut i = 0usize;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            forall|j: int| 0 <= j < i && eligible(#[trigger] rows@[j]) ==>
                best.is_some() && rows@[j].seq <= best.unwrap(),
            best.is_some() ==> exists|j: int| 0 <= j < i && eligible(#[trigger] rows@[j]) && rows@[j].seq == best.unwrap(),
        decreases rows@.len() - i,
    {
        let r = &rows[i];
        if digest_binding::candidate(r.complete, r.source, r.declared, r.evidence) && r.computed {
            let direct = digest_binding::bound_artifact(r.computed, r.declared, r.evidence);
            assert(direct);
            if best.is_none() || digest_binding::newer(best.unwrap(), r.seq) {
                best = Some(r.seq);
                assert(eligible(rows@[i as int]));
            }
        }
        i += 1;
    }
    best
}

}
