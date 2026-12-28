#[path = "../../crates/vb_core/src/engine/action_failure_route/wrapped_step.rs"]
mod wrapped_step;

use vstd::prelude::*;

verus! {

/// What a node of a plan says about failures.
pub struct Node {
    /// The handler that the step names itself.
    pub own: Option<u16>,
    /// The body and the handler, when the node is an error handler.
    pub wraps: Option<(u16, u16)>,
}

spec fn names(plan: Seq<Node>, at: int, failed: u16, handler: u16) -> bool {
    ||| at == failed && plan[at].own == Some(handler)
    ||| plan[at].wraps matches Some((body, to)) && to == handler && (at == failed || body == failed)
}

/// Finds a handler and the node that names it: the failed step first, then every
/// node of the plan. A failure goes to a handler only if a node of the plan
/// names it for that very step, and nowhere only if no node does.
fn find(plan: &[Node], failed: u16) -> (out: Option<(usize, u16)>)
    requires plan@.len() <= u16::MAX,
    ensures
        out matches Some((at, handler)) ==> at < plan@.len()
            && names(plan@, at as int, failed, handler),
        out is None ==> forall|i: int, to: u16| 0 <= i < plan@.len()
            ==> !#[trigger] names(plan@, i, failed, to),
{
    if (failed as usize) < plan.len() {
        if let Some(handler) = plan[failed as usize].own {
            return Some((failed as usize, handler));
        }
    }
    let mut at: usize = 0;
    while at < plan.len()
        invariant
            at <= plan@.len() <= u16::MAX,
            failed < plan@.len() ==> plan@[failed as int].own is None,
            forall|i: int, to: u16| 0 <= i < at ==> !#[trigger] names(plan@, i, failed, to),
        decreases plan@.len() - at,
    {
        if let Some((body, to)) = plan[at].wraps {
            if wrapped_step::answers_for(at as u16, body, failed) {
                return Some((at, to));
            }
        }
        at += 1;
    }
    None
}

}
