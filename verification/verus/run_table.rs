#[path = "../../crates/vb_runtime/src/shard/run_table.rs"]
mod run_table;

use vstd::prelude::*;

verus! {

pub enum Move { Admit, TakeOut, PutBack, End }

/// Runs come, go out for a step, come back and end in any order. The shard never
/// holds more than its capacity, wherever the runs are, and it only refuses a
/// run when it is full.
fn serve(moves: &[Move], capacity: usize) -> (out: (usize, usize, bool))
    ensures out.0 + out.1 <= capacity, out.2 ==> capacity <= moves@.len(),
{
    let mut stored: usize = 0;
    let mut away: usize = 0;
    let mut refused = false;
    let mut i: usize = 0;
    while i < moves.len()
        invariant
            i <= moves@.len(), stored + away <= capacity, stored + away <= i,
            refused ==> capacity <= i,
        decreases moves@.len() - i,
    {
        match &moves[i] {
            Move::Admit => {
                if run_table::has_room(run_table::held(stored, away), capacity) {
                    stored += 1;
                } else {
                    refused = true;
                }
            },
            Move::TakeOut => if stored > 0 {
                stored -= 1;
                away += 1;
            },
            Move::PutBack => if away > 0 {
                away -= 1;
                stored += 1;
            },
            Move::End => if stored > 0 {
                stored -= 1;
            },
        }
        i += 1;
    }
    (stored, away, refused)
}

/// A shard without places takes no run.
fn closed(stored: usize, away: usize) -> (out: bool)
    ensures !out,
{
    run_table::has_room(run_table::held(stored, away), 0)
}

}
