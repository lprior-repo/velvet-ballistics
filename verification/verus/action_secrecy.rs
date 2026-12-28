#[path = "../../crates/vb_core/src/action/action_secrecy.rs"]
mod action_secrecy;
use vstd::prelude::*;
verus! {
// The two bits distinguish raw, derived, and nonsecret. An untouched
// nonsecret keeps its original variant in the pinned caller.
fn propagate(raw: bool, derived: bool, external: &Vec<bool>) -> (result: (bool, bool))
    requires !(raw && derived),
    ensures
        (result.0 || result.1) == (raw || derived),
        result.0 == (raw && !external@.contains(true)),
        result.1 == (derived || (raw && external@.contains(true))),
{
    let mut r = raw;
    let mut d = derived;
    let mut i = 0usize;
    while i < external.len()
        invariant
            i <= external@.len(), (r || d) == (raw || derived), !(r && d),
            r == (raw && forall|k: int| 0 <= k < i ==> !(#[trigger] external@[k])),
        decreases external.len() - i,
    {
        if action_secrecy::derive(external[i], r, d) { r = false; d = true; }
        i += 1;
    }
    (r, d)
}
}
