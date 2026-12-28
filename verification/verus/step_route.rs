#[path = "../../crates/vb_runtime/src/engine/step_route.rs"]
mod step_route;
use vstd::prelude::*;
verus! {

// Each row is a dispatch observation: continued, finished, retry-safe,
// transient. Only the first nonsuccess may be considered for retry.
type Observation = (bool, bool, bool, bool);
fn stop(rows: &Vec<Observation>) -> (out: (usize, bool))
    ensures out.0 <= rows@.len(),
        forall|k: int| 0 <= k < out.0 ==> (#[trigger] rows@[k]).0 || rows@[k].1,
        out.0 < rows@.len() ==> {
            let r = rows@[out.0 as int]; !r.0 && !r.1 && out.1 == (r.2 && r.3)
        },
        out.0 == rows@.len() ==> !out.1,
{
    let mut i = 0usize;
    while i < rows.len()
        invariant i <= rows@.len(), forall|k: int| 0 <= k < i ==> (#[trigger] rows@[k]).0 || rows@[k].1,
        decreases rows.len() - i,
    {
        let (continued, finished, safe, transient) = rows[i];
        if !step_route::success(continued, finished) { return (i, step_route::retry(safe, transient)); }
        i += 1;
    }
    (i, false)
}

}
