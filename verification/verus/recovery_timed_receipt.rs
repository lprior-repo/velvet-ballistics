#[path = "../../crates/vb_storage/src/recovery/replay/summary/hydrate/receipts/evidence/refusal.rs"]
mod refusal;
use refusal::Suspension;
use vstd::prelude::*;

verus! {

fn exclusive(kind: Suspension) -> (result: (bool, bool))
    ensures
        !(result.0 && result.1),
        (result.0 || result.1) == (kind == Suspension::Until
            || kind == Suspension::Event(true) || kind == Suspension::Ask(true)),
{
    (refusal::timed(kind, false), refusal::timed(kind, true))
}

fn neighbors(step: u16, answer: u16, rows: (u64, u64, u64)) -> (accepted: bool)
    ensures
        accepted == (rows.0 as int + 2 == rows.2 as int && rows.0 < rows.1 < rows.2),
        rows.1 == u64::MAX || rows.1 == 0 ==> !accepted,
{
    refusal::answer_matches(1, step, step, answer, answer, answer, rows)
}

} // verus!
