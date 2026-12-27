#[path = "../../crates/vb_runtime/src/shard/queue_depth.rs"]
mod queue_depth;

use vstd::prelude::*;

verus! {

pub enum Move { Enqueue(Option<u32>), Take }

/// What the index holds for one run: no entry stands for zero commands.
spec fn waiting(entry: Option<u32>) -> int {
    match entry { Some(n) => n as int, None => 0 }
}

/// Any order of commands that arrive and leave. The entry always equals the
/// commands that were accepted and not taken, an entry never says zero, and no
/// command enters above the limit that was recorded for the run.
fn serve(moves: &[Move], recorded: u32) -> (entry: Option<u32>)
    ensures waiting(entry) <= recorded, entry is Some ==> entry->0 > 0,
{
    let mut entry: Option<u32> = None;
    let mut i: usize = 0;
    let ghost mut held: int = 0;
    while i < moves.len()
        invariant
            i <= moves@.len(), held == waiting(entry), 0 <= held <= recorded,
            entry is Some ==> entry->0 > 0,
        decreases moves@.len() - i,
    {
        let current = match entry { Some(n) => n, None => 0 };
        match &moves[i] {
            Move::Enqueue(own) => {
                let limit = queue_depth::tighter(*own, Some(recorded));
                assert(limit is Some && limit->0 <= recorded);
                if let Some(next) = queue_depth::one_more(current, limit) {
                    entry = Some(next);
                    proof { held = held + 1; }
                } else {
                    assert(current >= limit->0);
                }
            },
            Move::Take => {
                if entry.is_some() {
                    entry = queue_depth::one_less(current);
                    proof { held = held - 1; }
                }
            },
        }
        i += 1;
    }
    entry
}

/// The order in which the limits are read does not matter.
fn order(a: Option<u32>, b: Option<u32>, c: Option<u32>) {
    let x = queue_depth::tighter(queue_depth::tighter(a, b), c);
    let y = queue_depth::tighter(a, queue_depth::tighter(c, b));
    assert(x == y);
}

}
