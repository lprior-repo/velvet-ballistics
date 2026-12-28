#[path = "../../crates/vb_runtime/src/runtime/recovery_product/attempt_kernel.rs"]
mod attempt_kernel;

use attempt_kernel::{Attempt, AttemptRow};
use vstd::prelude::*;

verus! {

/// Reads a whole journal. When it is accepted, the attempt it ends on is one
/// more than the number of checkpoints, and every checkpoint stands right
/// behind a failure of the attempt before it.
fn read(rows: &[AttemptRow]) -> (out: Option<Attempt>)
    requires rows@.len() < u32::MAX,
    ensures match out {
        Some(at) => at.granted is None && at.current == 1 + grants(rows@, rows@.len() as int)
            && forall|k: int| 0 <= k < rows@.len() && #[trigger] is_grant(rows@[k])
                ==> k > 0 && follows_failure(rows@[k - 1], rows@[k]),
        None => true,
    },
{
    let mut at = attempt_kernel::first();
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            at.current + (if at.granted is Some { 1int } else { 0 }) == 1 + grants(rows@, i as int),
            at.granted is Some ==> at.granted->0 == at.current + 1,
            at.just_failed ==> i > 0 && rows@[i - 1] == AttemptRow::Failed(at.current),
            forall|k: int| 0 <= k < i && #[trigger] is_grant(rows@[k])
                ==> k > 0 && follows_failure(rows@[k - 1], rows@[k]),
        decreases rows@.len() - i,
    {
        reveal_with_fuel(grants, 2);
        match attempt_kernel::follow(at, rows[i]) {
            Some(next) => at = next,
            None => return None,
        }
        i += 1;
    }
    if attempt_kernel::complete(at) { Some(at) } else { None }
}

spec fn is_grant(row: AttemptRow) -> bool {
    match row { AttemptRow::Granted(_) => true, _ => false }
}

spec fn follows_failure(before: AttemptRow, row: AttemptRow) -> bool {
    match (before, row) {
        (AttemptRow::Failed(failed), AttemptRow::Granted(granted)) => failed + 1 == granted,
        _ => false,
    }
}

spec fn grants(rows: Seq<AttemptRow>, upto: int) -> int
    decreases upto,
{
    if upto <= 0 { 0 } else {
        grants(rows, upto - 1) + (if is_grant(rows[upto - 1]) { 1int } else { 0 })
    }
}

}
