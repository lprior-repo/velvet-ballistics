#[path = "../../crates/vb_http/src/projection_policy.rs"]
mod projection_policy;

use vstd::prelude::*;
use projection_policy::Projection;
verus! {

/// An observation history first becomes eligible for decoding at exactly
/// the first JSON 200. Neither a prior JSON error nor a later success
/// lends its status or media to a different response.
fn first_json(responses: &[(u16, bool)]) -> (at: usize)
    ensures
        at <= responses.len(),
        at < responses.len() ==> responses@[at as int] == (200u16, true),
        forall|j: int| 0 <= j < at ==> #[trigger] responses@[j] != (200u16, true),
{
    let mut i = 0usize;
    while i < responses.len()
        invariant
            i <= responses.len(),
            forall|j: int| 0 <= j < i ==> #[trigger] responses@[j] != (200u16, true),
        decreases responses.len() - i,
    {
        let (status, json) = responses[i];
        match projection_policy::select(status, json) {
            Projection::Decode => return i,
            _ => i += 1,
        }
    }
    i
}

/// The projection pipeline cannot confuse a valid zero count with a
/// refusal. Any produced value belongs to this response and is unchanged.
fn project(status: u16, json: bool, decoded: Option<i64>) -> (out: Option<i64>)
    ensures
        (out is Some) == (status == 200 && json && decoded is Some && decoded->0 >= 0),
        out is Some ==> out == decoded,
{
    match (projection_policy::select(status, json), decoded) {
        (Projection::Decode, Some(value)) => {
            if projection_policy::countable(value) { Some(value) } else { None }
        }
        _ => None,
    }
}
}
