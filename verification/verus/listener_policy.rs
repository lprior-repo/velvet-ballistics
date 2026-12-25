#[path = "../../crates/vb_ipc/src/server/listener_policy.rs"]
mod listener_policy;

use listener_policy::{AcceptOutcome, AcceptStep};
use vstd::prelude::*;

verus! {

/// One accept turn over whatever the operating system answers. The listener
/// stops only when it is itself broken, and it never forgets a connection it
/// could not take: a turn that ends early asks for another turn.
fn accept_turn(answers: &[AcceptOutcome]) -> (out: (bool, bool))
    ensures
        !out.0 ==> exists|i: int| 0 <= i < answers@.len() && answers@[i] == AcceptOutcome::Broken,
        out.1 ==> exists|i: int| 0 <= i < answers@.len() && answers@[i] == AcceptOutcome::Failed,
        (forall|i: int| 0 <= i < answers@.len() ==>
            (#[trigger] answers@[i] == AcceptOutcome::Accepted || answers@[i] == AcceptOutcome::Interrupted))
            ==> out == (true, false),
{
    let mut i: usize = 0;
    while i < answers.len()
        invariant i <= answers@.len(),
        decreases answers@.len() - i,
    {
        match listener_policy::next(answers[i]) {
            AcceptStep::Admit | AcceptStep::Again => { i += 1; },
            AcceptStep::Idle => {
                assert(answers@[i as int] == AcceptOutcome::WouldBlock);
                return (true, false);
            },
            AcceptStep::Defer => {
                assert(answers@[i as int] == AcceptOutcome::Failed);
                return (true, true);
            },
            AcceptStep::Stop => {
                assert(answers@[i as int] == AcceptOutcome::Broken);
                return (false, false);
            },
        }
    }
    (true, false)
}

}
