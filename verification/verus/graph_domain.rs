#[path = "../../crates/vb_core/src/budget/graph_domain.rs"]
mod graph_domain;

use vstd::prelude::*;

verus! {

pub fn append_node(entry: usize, old: usize, new: usize, repeated: bool) -> (result: (bool, bool))
    requires old <= new,
    ensures result.0, result.1,
{
    let was_valid = graph_domain::in_range(entry, old);
    let still_valid = graph_domain::in_range(entry, new);
    let composed = graph_domain::compose_gathers(old, repeated);
    let still_composed = graph_domain::compose_gathers(new, repeated);
    (!was_valid || still_valid, !composed || still_composed)
}

} // verus!
