#[path = "../../crates/vb_runtime/src/shard/types/migration/move_kernel.rs"]
mod move_kernel;

use move_kernel::{Moved, Side};
use vstd::prelude::*;

verus! {

/// Moves the staged commands one by one until one is refused, then either keeps
/// the move or takes it back. Wherever it stops, each command is in exactly one
/// queue: all have moved, or both queues have what they had.
fn shift(target_had: usize, source_had: usize, refused_at: usize) -> (out: (bool, Side, Side))
    requires target_had + source_had <= usize::MAX,
    ensures
        out.0 ==> out.1.waiting == target_had + source_had && out.2.waiting == 0,
        !out.0 ==> out.1.waiting == target_had && out.2.waiting == source_had,
        out.1.staged == 0 && out.2.staged == 0,
        out.0 <==> refused_at >= source_had,
{
    let mut target = Side { fenced: true, original: target_had, waiting: target_had, staged: 0 };
    let mut source = Side { fenced: true, original: source_had, waiting: 0, staged: source_had };
    let begins = move_kernel::may_begin(target, source, true, Some(source_had));
    assert(begins);
    while source.staged > 0 && source.original - source.staged < refused_at
        invariant
            target.original == target_had, source.original == source_had, source.waiting == 0,
            source.staged <= source_had, target.staged == 0,
            target.waiting + source.staged == target_had + source_had,
            target_had + source_had <= usize::MAX,
            source_had - source.staged <= refused_at,
        decreases source.staged,
    {
        source.staged = source.staged - 1;
        target.waiting = target.waiting + 1;
    }
    if let Moved::All = move_kernel::moved(target, source) {
        return (true, target, source);
    }
    target.staged = target.waiting;
    target.waiting = 0;
    let back = move_kernel::to_give_back(target.staged, target.original);
    assert(back is Some);
    if let Some(back) = back {
        target.waiting = target.staged - back;
        target.staged = 0;
        source.waiting = back + source.staged;
        source.staged = 0;
    }
    let both = move_kernel::is_restored(target) && move_kernel::is_restored(source);
    assert(both);
    (false, target, source)
}

/// The depths that the commands of one run bring along, one after the other.
/// Each is recorded only if the run holds it, so the depth that stays recorded
/// is never above any of them and never below what waits.
fn restrict(waiting: u32, first: u32, depths: &[u32]) -> (out: Option<u32>)
    requires waiting <= first,
    ensures out matches Some(depth) ==> waiting <= depth && depth <= first
        && forall|i: int| 0 <= i < depths@.len() ==> depth <= #[trigger] depths@[i],
{
    let mut depth = first;
    let mut i: usize = 0;
    while i < depths.len()
        invariant
            i <= depths@.len(), waiting <= depth <= first,
            forall|k: int| 0 <= k < i ==> depth <= #[trigger] depths@[k],
        decreases depths@.len() - i,
    {
        let tightest = if depths[i] < depth { depths[i] } else { depth };
        if !move_kernel::holds_depth(waiting, tightest) {
            return None;
        }
        depth = tightest;
        i += 1;
    }
    Some(depth)
}

/// A move never empties a shard into itself or into a shard that is not there.
fn a_move_has_a_place(source: usize, target: usize, shards: usize) -> (out: bool)
    requires source < shards,
    ensures out ==> target < shards && target != source,
{
    matches!(move_kernel::place_for(source, target, shards), move_kernel::Target::Other)
}

}
