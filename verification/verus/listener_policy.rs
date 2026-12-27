#[path = "../../crates/vb_ipc/src/server/listener_policy.rs"]
mod listener_policy;

use listener_policy::{AcceptOutcome, AcceptStep};
use vstd::prelude::*;

verus! {

/// One accept turn over whatever the operating system answers, with a limit on
/// the calls. How it ends names the last answer seen: it waits for the next
/// announcement only after an empty line, ends the service only for a broken
/// listener, and in every other case comes back by itself.
fn accept_turn(answers: &[AcceptOutcome]) -> (out: AcceptStep)
    requires answers@.len() > 0,
    ensures
        out != AcceptStep::Continue,
        out == AcceptStep::Listen ==> exists|i: int| 0 <= i < answers@.len()
            && answers@[i] == AcceptOutcome::WouldBlock,
        out == AcceptStep::Later ==> exists|i: int| 0 <= i < answers@.len()
            && answers@[i] == AcceptOutcome::Failed,
        out == AcceptStep::Stop ==> exists|i: int| 0 <= i < answers@.len()
            && answers@[i] == AcceptOutcome::Broken,
        out == AcceptStep::Soon <==> forall|i: int| 0 <= i < answers@.len() ==>
            (#[trigger] answers@[i] == AcceptOutcome::Accepted
                || answers@[i] == AcceptOutcome::Interrupted),
{
    let mut i: usize = 0;
    loop
        invariant_except_break
            i < answers@.len(),
        invariant
            answers@.len() > 0,
            forall|j: int| 0 <= j < i ==> (#[trigger] answers@[j] == AcceptOutcome::Accepted
                || answers@[j] == AcceptOutcome::Interrupted),
        decreases answers@.len() - i,
    {
        let step = listener_policy::next(answers[i], i == answers.len() - 1);
        assert(answers@[i as int] == answers@[i as int]);
        match step {
            AcceptStep::Continue => { i += 1; },
            _ => { return step; },
        }
    }
}

}
