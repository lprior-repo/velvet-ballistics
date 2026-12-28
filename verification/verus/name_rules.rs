#[path = "../../crates/vb_core/src/action/name_rules.rs"]
mod name_rules;
use vstd::prelude::*;
verus! {

// Decoded names are tested on their original byte length but emptiness is
// measured after trimming. Whitespace is determined by the Rust Unicode scan.
fn names(rows: &Vec<(usize, usize, bool)>, limit: usize) -> (ok: bool)
    ensures ok == forall|k: int| 0 <= k < rows@.len() ==> {
        let r = #[trigger] rows@[k]; r.0 > 0 && r.1 <= limit && !r.2
    },
{
    let mut i = 0usize;
    while i < rows.len()
        invariant i <= rows@.len(),
            forall|k: int| 0 <= k < i ==> {
                let r = #[trigger] rows@[k]; r.0 > 0 && r.1 <= limit && !r.2
            },
        decreases rows.len() - i,
    {
        let (trimmed, raw, whitespace) = rows[i];
        if !name_rules::nonempty(trimmed) || !name_rules::bounded(raw, limit) || whitespace { return false; }
        i += 1;
    }
    true
}

}
