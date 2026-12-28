#[path = "../../crates/vb_runtime/src/manual_gate/participants.rs"]
mod participants;

use vstd::prelude::*;

verus! {

pub fn open_then_decide(gate: bool, requester: bool, actor: bool, same: bool, role: bool) -> (out: (bool, bool))
    ensures out.1 ==> out.0, out.1 == (out.0 && actor && same && role),
{
    let open = participants::check(gate, true, requester);
    let decision = participants::check(gate, actor, requester);
    (open.is_none(), decision.is_none() && participants::submitted(same, role))
}

} // verus!
