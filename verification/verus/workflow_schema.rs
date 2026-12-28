#[path = "../../crates/vb_core/src/workflow/schema_policy.rs"]
mod schema_policy;
use vstd::prelude::*;

verus! {
pub fn default_choice(inline: bool, cold: bool) -> (ok: bool)
    ensures ok == (inline != cold),
{
    schema_policy::unambiguous(inline, cold) && schema_policy::omittable(true, inline, cold)
}

pub fn keyword_chain(list: bool, object: bool, element: bool, extra: bool) -> (ok: bool)
    requires !(list && object),
    ensures ok ==> !(element && extra),
{
    schema_policy::applicable(element, list) && schema_policy::applicable(extra, object)
}
} // verus!
