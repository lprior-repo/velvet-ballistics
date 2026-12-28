#[path = "../../crates/vb_runtime/src/engine/execute/lane_limits.rs"]
mod lane_limits;
use vstd::prelude::*;
verus! {

// Repeated completions cannot exceed the branch count. Every nonempty
// suffix admits a bounded batch at positive concurrency, including the tail.
fn drain(done: usize, count: usize, width: usize, limit: usize) -> (out: Option<usize>)
    requires width > 0,
    ensures match out {
        None => count > limit || done > count,
        Some(rounds) => count <= limit && done <= count && rounds <= count - done
            && (rounds == 0 <==> done == count),
    },
{
    if !lane_limits::fits(count, limit) || !lane_limits::fits(done, count) { return None; }
    let mut cursor = done;
    let mut rounds = 0usize;
    while lane_limits::pending(cursor, count)
        invariant
            done <= cursor <= count <= limit, width > 0,
            rounds <= cursor - done, rounds == 0 <==> cursor == done,
        decreases count - cursor,
    {
        let n = lane_limits::smaller(lane_limits::smaller(width, count - cursor), limit);
        assert(0 < n <= width && n <= limit);
        cursor += n;
        rounds += 1;
    }
    Some(rounds)
}
}
