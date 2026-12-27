#[path = "../../crates/vb_storage/src/journal/startup_discovery/decision.rs"]
mod decision;

use decision::{RowsVerdict, judge};
use vstd::prelude::*;

verus! {

/// What the rows of one stored run say, as startup discovery reads them.
pub struct Facts {
    pub damaged: bool,
    pub over: bool,
    pub admitted: bool,
    pub rows: u64,
}

pub open spec fn healthy(facts: Facts, limit: u64) -> bool {
    !facts.damaged && !facts.over && facts.admitted && facts.rows <= limit
}

/// Counts the runs that startup hands on as live. It is the number of healthy
/// runs, so no run costs another one its place, however large or damaged it is.
pub fn live_runs(runs: &[Facts], limit: u64) -> (live: Vec<bool>)
    ensures
        live@.len() == runs@.len(),
        forall|i: int| 0 <= i < runs@.len() ==> #[trigger] live@[i] == healthy(runs@[i], limit),
{
    let mut live: Vec<bool> = Vec::new();
    let mut i: usize = 0;
    while i < runs.len()
        invariant
            i <= runs@.len(),
            live@.len() == i,
            forall|j: int| 0 <= j < i ==> #[trigger] live@[j] == healthy(runs@[j], limit),
        decreases runs@.len() - i,
    {
        let run = &runs[i];
        let verdict = judge(run.damaged, run.over, run.rows <= limit, run.admitted);
        live.push(matches!(verdict, RowsVerdict::Live));
        i += 1;
    }
    live
}

/// A damaged run is never taken for a finished one, and a finished one is never too large.
pub fn damage_is_seen_first(over: bool, fits: bool, admitted: bool)
{
    let damaged = judge(true, over, fits, admitted);
    let finished = judge(false, true, fits, admitted);
    assert(damaged == RowsVerdict::Damaged && finished == RowsVerdict::Over);
}

} // verus!
