#[path = "../../crates/vb_core/src/workflow/secret_policy.rs"]
mod secret_policy;
use vstd::prelude::*;

verus! {
pub fn root_phases(present: bool, expected: bool, secret: bool) -> (out: (bool, bool))
    ensures out.1 ==> out.0 && present && expected && secret,
        out.0 && !out.1 ==> !present,
{
    (secret_policy::root_valid(false, present, expected, secret),
     secret_policy::root_valid(true, present, expected, secret))
}

pub fn protected_writes(normal: bool, error: bool, later: bool) -> (ok: bool)
    ensures ok ==> !(normal || error || later),
{
    secret_policy::untouched(normal, error) && secret_policy::untouched(later, false)
}
// Copying to a temporary leaves the source intact. A destructive join back
// touches both endpoints, except when the two slots alias.
pub fn round_trip(a: u16, b: u16, watch: u16) -> (writes: (bool, bool))
    ensures writes.0 ==> writes.1,
        writes.1 == (a != b && (watch == a || watch == b)),
        writes.0 == (watch == b && a != b),
{
    (secret_policy::changes(watch == b, watch == a),
     secret_policy::moves(a == b, watch == a, watch == b))
}

} // verus!
