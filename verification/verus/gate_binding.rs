#[path = "../../crates/vb_runtime/src/shard/helpers/gate_binding.rs"]
mod gate_binding;

use gate_binding::Compared;
use vstd::prelude::*;

verus! {

pub enum Event {
    /// The run fails and an operator starts it again.
    Retry,
    /// A gate that was made for this attempt is opened, answered or used to
    /// let its action run.
    Use(u16),
}

/// The attempts of one run and any use of gates. Every use that is let through
/// is one of a gate of the attempt that runs then, so an approval that was
/// given before a retry never lets an action of the retry run.
fn serve(events: &[Event]) -> (out: Ghost<Seq<(u16, u16)>>)
    ensures
        forall|i: int| 0 <= i < out@.len() ==> (#[trigger] out@[i]).0 == out@[i].1,
        forall|i: int, j: int| 0 <= i < j < out@.len() ==> (#[trigger] out@[i]).0 <= (#[trigger] out@[j]).0,
{
    let ghost mut used: Seq<(u16, u16)> = Seq::empty();
    let mut attempt: u16 = 1;
    let mut i: usize = 0;
    while i < events.len()
        invariant
            i <= events@.len(),
            forall|k: int| 0 <= k < used.len() ==> (#[trigger] used[k]).0 == used[k].1 && used[k].0 <= attempt,
            forall|j: int, k: int| 0 <= j < k < used.len() ==> (#[trigger] used[j]).0 <= (#[trigger] used[k]).0,
        decreases events@.len() - i,
    {
        match &events[i] {
            Event::Retry => {
                if let Some(next) = attempt.checked_add(1) { attempt = next; }
            },
            Event::Use(bound) => {
                let compared = Compared {
                    same_artifact: true, bound_attempt: *bound, run_attempt: attempt,
                    same_policy: true, same_input: true,
                };
                if gate_binding::first_difference(compared).is_none() {
                    proof { used = used.push((*bound, attempt)); }
                }
            },
        }
        i += 1;
    }
    Ghost(used)
}

}
