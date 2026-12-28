#[path = "../../crates/vb_core/src/frame/taint_read.rs"]
mod taint_read;
use vstd::prelude::*;
verus! {
// Only an uninitialized cell may supply the policy default. Out-of-frame
// reads and missing markers in live cells stop the scan instead.
type Cell = (Option<bool>, bool);
spec fn usable(c: Cell) -> bool { c.0 == Some(false) || (c.0 == Some(true) && c.1) }
fn policy(cells: &Vec<Cell>) -> (out: Option<Vec<bool>>)
    ensures match out {
        None => exists|k: int| 0 <= k < cells@.len() && !usable(#[trigger] cells@[k]),
        Some(defaults) => defaults@.len() == cells@.len() &&
            forall|k: int| 0 <= k < cells@.len() ==> usable(#[trigger] cells@[k]) &&
                (defaults@[k] == (cells@[k].0 == Some(false))),
    },
{
    let mut defaults = Vec::new();
    let mut i = 0usize;
    while i < cells.len()
        invariant i <= cells@.len(), defaults@.len() == i,
            forall|k: int| 0 <= k < i ==> usable(#[trigger] cells@[k]) &&
                (defaults@[k] == (cells@[k].0 == Some(false))),
        decreases cells.len() - i,
    {
        let (init, marked) = cells[i];
        match taint_read::classify(init, marked) {
            taint_read::Read::Missing => { assert(!usable(cells@[i as int])); return None; },
            taint_read::Read::Present => defaults.push(false),
            taint_read::Read::Empty => defaults.push(true),
        }
        i += 1;
    }
    Some(defaults)
}
}
