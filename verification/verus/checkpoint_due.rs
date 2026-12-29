#[path = "../../crates/vb_runtime/src/shard/checkpoint_due.rs"]
mod checkpoint_due;

use vstd::prelude::*;

verus! {
fn eligible(rows: u64, last: u64, every: u64, paused: bool) -> (out: bool)
    ensures
        out ==> paused && last < rows && 0 < every <= rows - last,
        !paused || every == 0 || rows <= last ==> !out,
        paused && every > 0 && rows as int == last as int + every as int ==> out,
{
    checkpoint_due::due(rows, last, every, paused)
}

fn slice(next: u64, synced: u64) -> (remaining: u64)
    requires next < synced,
    ensures remaining < synced - next,
            synced - next - remaining <= 256,
            remaining == 0 <==> synced - next <= 256,
{
    synced - checkpoint_due::end(next, synced)
}
}
