#[path = "../../crates/vb_runtime/src/recovery/full/pending/events/pending_effect.rs"]
mod pending_effect;

use vstd::prelude::*;

verus! {

// Only resolution candidates after a schedule. Validation and rescheduling
// belong to the separate pending_authority and pending_ticket proofs.
fn first_resolution(rows: &[(u64, u16, u16)], run: u64, step: u16, action: u16)
    -> (found: Option<usize>)
    ensures
        match found {
            None => forall|j: int| 0 <= j < rows@.len() ==>
                #[trigger] rows@[j] != (run, step, action),
            Some(i) => i < rows@.len() && rows@[i as int] == (run, step, action)
                && forall|j: int| 0 <= j < i ==> #[trigger] rows@[j] != (run, step, action),
        },
{
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            forall|j: int| 0 <= j < i ==> #[trigger] rows@[j] != (run, step, action),
        decreases rows@.len() - i,
    {
        let row = rows[i];
        if pending_effect::resolves(run, step, action, row.0, row.1, row.2) {
            return Some(i);
        }
        i += 1;
    }
    None
}

} // verus!
