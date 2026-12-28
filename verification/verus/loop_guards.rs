#[path = "../../crates/vb_runtime/src/engine/drive/loop_guards.rs"]
mod loop_guards;
use vstd::prelude::*;
verus! {

// The reset walk includes the latch, never the start or done step. Only a
// return to this loop's body can begin such a walk.
fn reset_range(start: u16, body: u16, control: u16, done: u16, pc: u16) -> (out: Option<Vec<u16>>)
    ensures match out {
        None => pc != body || start >= body || body >= control || control >= done,
        Some(steps) => {
            &&& pc == body && body < control
            &&& steps@.len() == control - body + 1
            &&& forall|k: int| 0 <= k < steps@.len() ==> #[trigger] steps@[k] == body + k
                && start < steps@[k] < done
        }
    },
{
    if !loop_guards::ordered(start, body, control, done) || !loop_guards::backedge(pc, body, control) {
        return None;
    }
    let mut steps = Vec::new();
    let mut i = body;
    while loop_guards::contains(body, i, control)
        invariant
            start < body < control < done, body <= i <= control + 1,
            steps@.len() == i - body,
            forall|k: int| 0 <= k < steps@.len() ==> #[trigger] steps@[k] == body + k && start < steps@[k] < done,
        decreases done - i,
    {
        steps.push(i);
        i += 1;
    }
    Some(steps)
}

// Normal completion (not a recovered exit) requires every nested region
// to have a done mark and every unlatched body to be skippable and untouched.
fn nested(rows: &Vec<(bool,bool,bool,bool)>) -> (ok: bool)
    ensures ok == forall|k: int| 0 <= k < rows@.len() ==> {
        let r = #[trigger] rows@[k]; r.0 && (!r.1 ==> r.2 && r.3)
    },
{
    let mut i = 0usize;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            forall|k: int| 0 <= k < i ==> {
                let r = #[trigger] rows@[k]; r.0 && (!r.1 ==> r.2 && r.3)
            },
        decreases rows.len() - i,
    {
        let (done, latch, optional, empty) = rows[i];
        if !loop_guards::completed(done, latch, optional, empty) { return false; }
        i += 1;
    }
    true
}

fn together(started: bool, children: &Vec<(bool,bool)>) -> (ok: bool)
    ensures ok == forall|k: int| 0 <= k < children@.len() ==>
        (if started { (#[trigger] children@[k]).0 } else { children@[k].1 }),
{
    let mut i = 0usize;
    while i < children.len()
        invariant i <= children@.len(),
            forall|k: int| 0 <= k < i ==>
                (if started { (#[trigger] children@[k]).0 } else { children@[k].1 }),
        decreases children.len() - i,
    {
        let (succeeded, pending) = children[i];
        if !loop_guards::consistent(started, succeeded, pending) { return false; }
        i += 1;
    }
    true
}
}
