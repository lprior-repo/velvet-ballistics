#[path = "../../crates/vb_runtime/src/shard/history_room.rs"]
mod history_room;

use vstd::prelude::*;

verus! {

/// One served piece of work, or the end of the run when there is no room for it. The
/// history never outgrows the limit, and a live run always has room for its ending.
fn serve(held: u64, writes: u64, serving: u64, ending: u64, limit: u64) -> (out: (u64, bool))
    requires held + ending <= limit, writes <= serving,
    ensures
        out.0 <= limit,
        out.1 ==> out.0 == held + writes && out.0 + ending <= limit,
        !out.1 ==> out.0 == held + ending && held + serving + ending > limit,
{
    if history_room::may_serve(held, serving, ending, limit) {
        (held + writes, true)
    } else {
        (held + ending, false)
    }
}

}
