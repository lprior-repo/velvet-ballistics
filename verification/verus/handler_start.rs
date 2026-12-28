#[path = "../../crates/vb_runtime/src/recovery/full/handler_start_kernel.rs"]
mod handler_start_kernel;

use handler_start_kernel::{LastMoves, Move};
use vstd::prelude::*;

verus! {

/// The rows that move the run.
spec fn moves(rows: Seq<Move>) -> Seq<Move>
    decreases rows.len(),
{
    if rows.len() == 0 { seq![] }
    else if rows.last() is None { moves(rows.drop_last()) }
    else { moves(rows.drop_last()).push(rows.last()) }
}

spec fn says(moved: Seq<Move>) -> LastMoves {
    let n = moved.len() as int;
    if n == 0 { LastMoves::Other } else {
        match moved[n - 1] {
            Move::ActionFailed(step) => LastMoves::Failed(step),
            Move::Started(step) => if n == 1 { LastMoves::Other } else {
                match moved[n - 2] {
                    Move::ActionFailed(failed) => LastMoves::StartedBehind(failed, step),
                    _ => LastMoves::Other,
                }
            },
            _ => LastMoves::Other,
        }
    }
}

/// The reader that keeps two words says of any journal what a reader that looks back from
/// its end says, however many rows of server starts and gates stand in between.
fn last_moves(rows: &[Move]) -> (out: LastMoves)
    ensures out == says(moves(rows@)),
{
    let mut at = LastMoves::Other;
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            at == says(moves(rows@.subrange(0, i as int))),
        decreases rows@.len() - i,
    {
        proof {
            let now = rows@.subrange(0, i + 1);
            assert(now.drop_last() =~= rows@.subrange(0, i as int));
            assert(now.last() == rows@[i as int]);
        }
        at = handler_start_kernel::after(at, rows[i]);
        i += 1;
    }
    proof { assert(rows@.subrange(0, i as int) =~= rows@); }
    at
}

}
