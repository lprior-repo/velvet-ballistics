#[path = "../../crates/vb_runtime/src/engine/drive/evidence_route.rs"]
mod evidence_route;
use vstd::prelude::*;
verus! {
// For any selected slot, arbitrarily many aliases produce exactly one
// emission if present and none otherwise. A boundary emits no local slots.
fn emissions(action: bool, ask: bool, occurrences: &Vec<bool>) -> (count: usize)
    ensures count == if !action && !ask && occurrences@.contains(true) { 1int } else { 0int },
{
    if !evidence_route::local(action, ask) { return 0; }
    let mut i = 0usize;
    let mut count = 0usize;
    while i < occurrences.len()
        invariant
            i <= occurrences@.len(),
            count == if exists|k: int| 0 <= k < i && #[trigger] occurrences@[k] { 1int } else { 0int },
        decreases occurrences.len() - i,
    {
        if evidence_route::emit(occurrences[i], count != 0) { count += 1; }
        i += 1;
    }
    count
}

// Iteration evidence never resumes past a done or invalid destination.
fn body_prefix(destinations: &Vec<(bool,bool)>) -> (n: usize)
    ensures
        n <= destinations@.len(),
        forall|k: int| 0 <= k < n ==> #[trigger] destinations@[k] == (false, true),
        n < destinations@.len() ==> destinations@[n as int] != (false, true),
{
    let mut n = 0usize;
    while n < destinations.len()
        invariant n <= destinations@.len(),
            forall|k: int| 0 <= k < n ==> #[trigger] destinations@[k] == (false, true),
        decreases destinations.len() - n,
    {
        let (done, body) = destinations[n];
        if !matches!(evidence_route::iteration(done, body), Some(true)) { return n; }
        n += 1;
    }
    n
}
}
