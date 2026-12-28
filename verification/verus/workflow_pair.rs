#[path = "../../crates/vb_core/src/workflow/pair_policy.rs"]
mod pair_policy;
use vstd::prelude::*;

verus! {
pub fn before_join(start: (bool, bool, bool), end: (bool, bool), link: (bool, bool)) -> (ok: bool)
    ensures ok ==> !(start.0 || end.0 || start.1 || end.1 || start.2) && link.0 && link.1,
{
    pair_policy::plain(start.0, start.1, start.2) && pair_policy::plain(end.0, end.1, false)
        && pair_policy::linked(link.0, link.1)
}
} // verus!
