#[path = "../../crates/vb_storage/src/recovery/complete_scalar/driver/events/admission/prefix_guard.rs"]
mod prefix_guard;

use prefix_guard::Prefix;
use vstd::prelude::*;

verus! {

// The possible next headers are exactly the unseen optional kinds plus a
// budget origin on a budgeted admission. No header can follow an origin.
fn eligible(p: Prefix, seq: u64) -> (out: (bool, bool, bool))
    ensures ({
        let open = p.accepted && p.admitted && !p.closed && !p.origin && p.next == seq;
        out == (open && !p.compatibility, open && !p.tenant, open && p.budgeted)
    }),
{
    (prefix_guard::optional(p, seq, true), prefix_guard::optional(p, seq, false),
        prefix_guard::origin(p, seq))
}

}
