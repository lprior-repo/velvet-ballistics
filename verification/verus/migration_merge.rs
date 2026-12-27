#[path = "../../crates/vb_runtime/src/shard/types/migration/merge_kernel.rs"]
mod merge_kernel;

use merge_kernel::{Merge, MigrationRunCounts};
use vstd::prelude::*;

verus! {

spec fn sound(counts: MigrationRunCounts) -> bool {
    counts.submissions <= counts.pending
        && (counts.retained_depth matches Some(limit) ==> counts.pending <= limit)
}

/// A run moves through many shards. No command is lost or invented on the way,
/// and no depth that a shard promised is ever broken.
fn travel(shards: &[MigrationRunCounts], start: MigrationRunCounts) -> (out: (MigrationRunCounts, Ghost<int>))
    requires sound(start), start.pending > 0,
    ensures
        sound(out.0),
        out.0.pending == start.pending + out.1@,
        start.retained_depth matches Some(limit) ==> out.0.pending <= limit,
{
    let mut held = start;
    let ghost mut met: int = 0;
    let mut i: usize = 0;
    while i < shards.len()
        invariant
            i <= shards@.len(), sound(held), held.pending > 0,
            held.pending == start.pending + met,
            start.retained_depth matches Some(limit) ==> held.pending <= limit
                && (held.retained_depth matches Some(now) && now <= limit),
        decreases shards@.len() - i,
    {
        match merge_kernel::merge(shards[i], held, None) {
            Merge::Merged(sum) => {
                proof { met = met + shards@[i as int].pending; }
                held = sum;
            },
            _ => {},
        }
        i += 1;
    }
    (held, Ghost(met))
}

fn fits(target: usize, source: usize, capacity: usize) -> (out: bool)
    ensures out == (target + source <= capacity),
{
    merge_kernel::queues_fit(target, source, capacity)
}

}
