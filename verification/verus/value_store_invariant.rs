#[path = "../../crates/vb_core/src/value_store/arena_cap.rs"]
mod arena_cap;

use vstd::prelude::*;

verus! {

/// Inserts are judged one by one, as `ValueStore::check_arena_cap` does. A
/// capped store never holds more than its cap, and refuses only when full.
pub fn insert_each(cap: u64, inserts: u64) -> (stored: u64)
    ensures
        cap == 0 ==> stored == inserts,
        cap != 0 ==> stored == (if inserts <= cap { inserts } else { cap }),
{
    let mut stored = 0u64;
    let mut tried = 0u64;
    while tried < inserts
        invariant
            tried <= inserts,
            cap == 0 ==> stored == tried,
            cap != 0 ==> stored == (if tried <= cap { tried } else { cap }),
        decreases inserts - tried,
    {
        if arena_cap::has_room(stored, cap) {
            stored += 1;
        }
        tried += 1;
    }
    stored
}

}
