#[path = "../../crates/vb_core/src/workflow/loop_policy.rs"]
mod loop_policy;
use vstd::prelude::*;

verus! {
pub fn repeat_endpoints(lo: usize, check: usize, hi: usize, slot: bool, body: bool, done: bool) -> (ok: bool)
    ensures ok ==> hi - lo >= 2 && check != hi && check != lo && slot && done,
{
    loop_policy::enters(true, true, body) && loop_policy::paired(slot, body, done, lo, check, hi)
}

pub fn error_detour(later: bool, handler: bool, kind: bool, start: bool, body: bool) -> (ok: bool)
    ensures ok ==> later && !handler && kind && start && body,
{
    loop_policy::exits(false, false, true, later) && loop_policy::enters(kind, start, body)
        && loop_policy::supported(true, handler)
}
} // verus!
