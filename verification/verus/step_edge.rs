#[path = "../../crates/vb_core/src/workflow/step_edge.rs"]
mod step_edge;

use vstd::prelude::*;

verus! {

pub struct Move {
    pub previous: u16,
    pub next: u16,
    pub successor: bool,
}

spec fn legal(step: Move) -> bool {
    step.next == step.previous || step.successor
}

/// Replay accepts a history exactly when every move repeats a step or follows
/// a control edge; the first illegal move is reported.
fn replay(history: &[Move]) -> (out: Option<usize>)
    ensures
        out.is_none() == (forall|i: int| 0 <= i < history@.len() ==> legal(#[trigger] history@[i])),
        out matches Some(at) ==> at < history@.len() && !legal(history@[at as int])
            && (forall|i: int| 0 <= i < at ==> legal(#[trigger] history@[i])),
{
    let mut i: usize = 0;
    while i < history.len()
        invariant
            i <= history@.len(),
            forall|j: int| 0 <= j < i ==> legal(#[trigger] history@[j]),
        decreases history@.len() - i,
    {
        let step = &history[i];
        if !step_edge::step_edge_allowed(step.previous, step.next, step.successor) {
            assert(!legal(history@[i as int]));
            return Some(i);
        }
        i += 1;
    }
    None
}

}
