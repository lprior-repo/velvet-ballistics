#[path = "../../crates/vb_storage/src/journal/startup_discovery/decision.rs"]
mod decision;

use vstd::prelude::*;

verus! {

use decision::charges_live;

/// Rows of the runs that are admitted and unfinished, over the first `n` runs.
pub open spec fn spec_charged(
    rows: Seq<u64>,
    admitted: Seq<bool>,
    terminal: Seq<bool>,
    n: int,
) -> int
    decreases n,
{
    if n <= 0 {
        0
    } else {
        spec_charged(rows, admitted, terminal, n - 1)
            + if admitted[n - 1] && !terminal[n - 1] { rows[n - 1] as int } else { 0int }
    }
}

/// Folds a list of runs into the live-budget charge.
pub fn charged_total(rows: &[u64], admitted: &[bool], terminal: &[bool]) -> (total: u64)
    requires
        rows.len() == admitted.len(),
        rows.len() == terminal.len(),
        rows.len() <= 1000,
        forall|j: int| 0 <= j < rows.len() ==> rows[j] <= 1000,
    ensures
        total as int == spec_charged(rows@, admitted@, terminal@, rows.len() as int),
{
    let mut total: u64 = 0;
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            rows.len() == admitted.len(),
            rows.len() == terminal.len(),
            rows.len() <= 1000,
            forall|j: int| 0 <= j < rows.len() ==> rows[j] <= 1000,
            0 <= i <= rows.len(),
            total as int == spec_charged(rows@, admitted@, terminal@, i as int),
            total as int <= 1000 * (i as int),
        decreases rows.len() - i,
    {
        if charges_live(admitted[i], terminal[i]) {
            total = total + rows[i];
        }
        i = i + 1;
    }
    total
}

pub fn charges_live_budget(admitted: bool, terminal: bool) -> (out: bool)
    ensures
        out == (admitted && !terminal),
{
    charges_live(admitted, terminal)
}

} // verus!
