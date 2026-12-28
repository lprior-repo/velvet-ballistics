#[path = "../../crates/vb_storage/src/input_projection.rs"]
mod input_projection;
use input_projection::Bundle;
use vstd::prelude::*;
verus! {
struct Row {
    sequence: u64, owner: u64, digest: bool, workflow: bool,
    owned: bool, version: bool, slots: bool, inputs: bool, resources: bool,
    projected: bool, roots: bool, checkpoint: bool,
}

spec fn consistent(r: Row) -> bool {
    r.owner == r.sequence && r.digest && r.workflow && (!r.owned ||
        (r.version && r.slots && r.inputs && r.resources && r.projected && r.roots && r.checkpoint))
}

/// Mixed scalar and owned rows have the same identity floor; a scalar
/// predecessor never exempts an owned row from canonical restoration.
fn restore_prefix(rows: Vec<Row>) -> (cut: usize)
    ensures cut <= rows@.len(),
        forall|j: int| 0 <= j < cut ==> consistent(#[trigger] rows@[j]),
        cut < rows@.len() ==> !consistent(rows@[cut as int]),
{
    let mut i = 0usize;
    while i < rows.len()
        invariant i <= rows@.len(), forall|j: int| 0 <= j < i ==> consistent(#[trigger] rows@[j]),
        decreases rows@.len() - i,
    {
        let r = &rows[i];
        let owner = input_projection::owner_matches(r.sequence, r.owner);
        if r.owned {
            if !owner || !input_projection::intact(r.version, r.digest)
                || !input_projection::projection(r.workflow, r.slots, r.inputs, r.resources)
                || !matches!(input_projection::bundle_status(r.projected, r.roots, r.checkpoint), Bundle::Matched) { return i; }
        } else if !input_projection::intact(owner, r.digest) || !input_projection::intact(r.workflow, r.digest) { return i; }
        i += 1;
    }
    i
}
}
