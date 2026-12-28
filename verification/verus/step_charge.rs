#[path = "../../crates/vb_runtime/src/recovery/full/step_charge.rs"]
mod step_charge;

use step_charge::{At, Kind, Row, Stage};
use vstd::prelude::*;

verus! {

/// What a row says about the steps of the run, without a look at the stage. A
/// step that began has run or will run, once. An action that failed and a
/// question that timed out take it back: the retry begins the step again.
spec fn runs(row: Row) -> int {
    match row {
        Row::Started(_) => 1,
        Row::ActionFailed(_) => -1,
        Row::AskTimedOut => -1,
        _ => 0,
    }
}

spec fn ran(rows: Seq<(u16, Row)>) -> int
    decreases rows.len(),
{
    if rows.len() == 0 { 0 } else { ran(rows.drop_last()) + runs(rows.last().1) }
}

/// The step of the last start stands in front of the run and has not run.
spec fn in_front(stage: Stage) -> int {
    if stage is Started || stage is Action { 1 } else { 0 }
}

/// Reads any journal, so any cut of one. The count of the frame that is rebuilt
/// there is the number of steps that ran, each once.
fn recover(rows: &[(u16, Row)], handler_next: bool) -> (out: Option<(At, u64)>)
    ensures out matches Some((at, executed)) ==> executed as int == ran(rows@) - in_front(at.stage),
{
    let mut at = At { stage: Stage::Ready, step: 0 };
    let mut executed: u64 = 0;
    let mut i: usize = 0;
    proof { assert(rows@.take(0) =~= Seq::empty()); }
    while i < rows.len()
        invariant
            i <= rows@.len(),
            executed as int + (if at.stage is OpenWait { 1int } else { 0 })
                == ran(rows@.take(i as int)) - in_front(at.stage),
        decreases rows@.len() - i,
    {
        proof {
            let next = rows@.take(i as int + 1);
            assert(next.drop_last() =~= rows@.take(i as int));
            assert(next.last() == rows@[i as int]);
        }
        let (next, charge) = step_charge::after(at, rows[i].0, rows[i].1)?;
        executed = step_charge::count(executed, charge)?;
        at = next;
        i += 1;
    }
    proof { assert(rows@.take(i as int) =~= rows@); }
    Some((at, step_charge::at_cut(at.stage, executed, handler_next)?))
}

/// A wait counts where it is entered: a cut at any point behind its entry, and
/// a cut behind its end, give the same count.
fn a_wait_counts_on_entry(step: u16, kind: Kind, executed: u64)
    requires kind is Wait || kind is OpenWait, executed < u64::MAX,
{
    let ready = At { stage: Stage::Ready, step };
    let Some((begun, cost)) = step_charge::after(ready, step, Row::Started(kind)) else {
        assert(false);
        return;
    };
    let Some(mut count) = step_charge::count(executed, cost) else { return; };
    let mut at = begun;
    if let Kind::Wait = kind {
        assert(step_charge::at_cut.ensures((at.stage, count, false), None));
        let Some((waiting, cost)) = step_charge::after(at, step, Row::WaitScheduled(kind)) else {
            assert(false);
            return;
        };
        let Some(entered) = step_charge::count(count, cost) else { return; };
        at = waiting;
        count = entered;
    }
    let inside = step_charge::at_cut(at.stage, count, false);
    assert(inside == Some((executed + 1) as u64));
    let Some((over, cost)) = step_charge::after(at, step, Row::WaitResolved(kind)) else {
        assert(false);
        return;
    };
    let Some(count) = step_charge::count(count, cost) else {
        assert(false);
        return;
    };
    let behind = step_charge::at_cut(over.stage, count, false);
    assert(behind == inside);
}

}
