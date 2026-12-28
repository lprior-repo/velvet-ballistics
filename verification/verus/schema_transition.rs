#[path = "../../crates/vb_storage/src/compat/schema_transition.rs"]
mod schema_transition;

use vstd::prelude::*;

verus! {

/// No chain of live upgrades and downgrades can cross a major version,
/// even if a migration exists or replay-only access is requested.
fn live_chain(start: (u16, u16, u16), path: Vec<((u16, u16, u16), bool, bool)>) -> (cut: usize)
    ensures
        cut <= path@.len(),
        forall|k: int| 0 <= k < cut ==> #[trigger] path@[k].0.0 == start.0,
        cut < path@.len() ==> path@[cut as int].0.0 != start.0,
{
    let mut held = start;
    let mut i = 0usize;
    while i < path.len()
        invariant
            i <= path@.len(),
            held.0 == start.0,
            forall|k: int| 0 <= k < i ==> #[trigger] path@[k].0.0 == start.0,
        decreases path@.len() - i,
    {
        let (required, migration, replay) = path[i];
        let step = schema_transition::transition(held, required, migration, replay);
        if schema_transition::live_refusal(step).is_some() {
            return i;
        }
        held = required;
        i += 1;
    }
    i
}

}
