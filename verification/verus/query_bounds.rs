#[path = "../../crates/vb_runtime/src/queries/query_bounds.rs"]
mod query_bounds;
use vstd::prelude::*;
verus! {

fn clamp(limit: u32) -> (out: u32)
    ensures
        out <= 256,
        limit <= 256 ==> out == limit,
        limit > 256 ==> out == 256,
{
    query_bounds::clamp_set_aside_limit(limit)
}

}
const CALLS: [&str; 1] = ["query_bounds::clamp_set_aside_limit"];
