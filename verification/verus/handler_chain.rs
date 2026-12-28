mod frame_marks;
pub use frame_marks::transition as frame;

#[path = "../../crates/vb_core/src/engine/signals/handler_chain.rs"]
mod handler_chain;
#[path = "../../crates/vb_core/src/frame/rearm_bounds.rs"]
mod rearm_bounds;

use frame::StepState;
use handler_chain::ChainStep;
use vstd::prelude::*;

verus! {

pub struct Plan {
    /// The handler of each step, if it has one.
    pub handler: Vec<Option<u16>>,
}

/// The step that stands `n` handlers after `failed`, when every one of them
/// lies further on and inside the region that ends at `control`.
spec fn after(handler: Seq<Option<u16>>, failed: u16, control: u16, n: nat) -> Option<u16>
    decreases n,
{
    if n == 0 {
        Some(failed)
    } else {
        match after(handler, failed, control, (n - 1) as nat) {
            Some(at) if at < handler.len() => match handler[at as int] {
                Some(next) if at < next <= control => Some(next),
                _ => None,
            },
            _ => None,
        }
    }
}

/// Some handler down the chain succeeded and all the ones before it failed.
spec fn recovers(plan: Plan, states: Seq<StepState>, failed: u16, control: u16, n: nat) -> bool {
    &&& n > 0
    &&& after(plan.handler@, failed, control, n) matches Some(end) && end < states.len()
        && states[end as int] == StepState::Succeeded
    &&& forall|k: nat| 0 < k < n ==> (#[trigger] after(plan.handler@, failed, control, k) matches Some(at)
        && at < states.len() && states[at as int] == StepState::Failed)
}

proof fn chain_moves_on(handler: Seq<Option<u16>>, failed: u16, control: u16, n: nat)
    ensures after(handler, failed, control, n) matches Some(at) ==> at >= failed + n,
    decreases n,
{
    if n > 0 { chain_moves_on(handler, failed, control, (n - 1) as nat); }
}

/// `RunFrame::recovered_by_handler` with the bounds of a serial region. It
/// never says that a failure was recovered unless a handler really succeeded,
/// and it ends within as many looks as the plan has steps.
fn recovered(plan: &Plan, states: &[StepState], failed: u16, control: u16) -> (out: bool)
    requires plan.handler@.len() == states@.len(),
    ensures out == exists|n: nat| #[trigger] recovers(*plan, states@, failed, control, n),
{
    let mut current = failed;
    let mut looks: usize = 0;
    while looks < plan.handler.len()
        invariant
            looks <= plan.handler@.len(), plan.handler@.len() == states@.len(),
            after(plan.handler@, failed, control, looks as nat) == Some(current),
            forall|k: nat| 0 < k <= looks ==> (#[trigger] after(plan.handler@, failed, control, k) matches Some(at)
                && at < states@.len() && states@[at as int] == StepState::Failed),
        decreases plan.handler@.len() - looks,
    {
        let next = if (current as usize) < plan.handler.len() { plan.handler[current as usize] } else { None };
        let handler = match next {
            Some(handler) => handler,
            None => { proof { stops(*plan, states@, failed, control, looks as nat); } return false; },
        };
        if handler as usize >= states.len() {
            proof { stops_outside(*plan, states@, failed, control, looks as nat, handler); }
            return false;
        }
        let owned = rearm_bounds::advances(current, handler, control);
        proof { reveal_with_fuel(after, 2); }
        match handler_chain::chain_step(owned, states[handler as usize]) {
            ChainStep::Recovered => {
                assert(recovers(*plan, states@, failed, control, (looks + 1) as nat));
                return true;
            },
            ChainStep::Follow => { current = handler; },
            ChainStep::Unrecovered => {
                proof { stops_at(*plan, states@, failed, control, looks as nat, handler); }
                return false;
            },
        }
        looks += 1;
    }
    proof {
        assert forall|n: nat| !#[trigger] recovers(*plan, states@, failed, control, n) by {
            if recovers(*plan, states@, failed, control, n) {
                chain_moves_on(plan.handler@, failed, control, n);
                assert(n < states@.len());
                assert(after(plan.handler@, failed, control, n) matches Some(at) && states@[at as int] == StepState::Failed);
            }
        }
    }
    false
}

proof fn none_after(handler: Seq<Option<u16>>, failed: u16, control: u16, n: nat, m: nat)
    requires after(handler, failed, control, n) is None, n <= m,
    ensures after(handler, failed, control, m) is None,
    decreases m,
{
    if n < m { none_after(handler, failed, control, n, (m - 1) as nat); }
}

proof fn stops(plan: Plan, states: Seq<StepState>, failed: u16, control: u16, looks: nat)
    requires
        after(plan.handler@, failed, control, looks + 1) is None,
        forall|k: nat| 0 < k <= looks ==> (#[trigger] after(plan.handler@, failed, control, k) matches Some(at)
            && at < states.len() && states[at as int] == StepState::Failed),
    ensures forall|n: nat| !#[trigger] recovers(plan, states, failed, control, n),
{
    assert forall|n: nat| !#[trigger] recovers(plan, states, failed, control, n) by {
        if n > looks { none_after(plan.handler@, failed, control, looks + 1, n); }
    }
}

proof fn stops_outside(plan: Plan, states: Seq<StepState>, failed: u16, control: u16, looks: nat, handler: u16)
    requires
        after(plan.handler@, failed, control, looks + 1) matches Some(at) ==> at == handler,
        handler >= states.len(), plan.handler@.len() == states.len(),
        forall|k: nat| 0 < k <= looks ==> (#[trigger] after(plan.handler@, failed, control, k) matches Some(at)
            && at < states.len() && states[at as int] == StepState::Failed),
    ensures forall|n: nat| !#[trigger] recovers(plan, states, failed, control, n),
{
    assert forall|n: nat| !#[trigger] recovers(plan, states, failed, control, n) by {
        if recovers(plan, states, failed, control, n) && n > looks + 1 {
            assert(after(plan.handler@, failed, control, looks + 1) is Some);
        }
    }
}

proof fn stops_at(plan: Plan, states: Seq<StepState>, failed: u16, control: u16, looks: nat, handler: u16)
    requires
        after(plan.handler@, failed, control, looks + 1) matches Some(at) ==> at == handler && handler < states.len()
            && states[at as int] != StepState::Succeeded && states[at as int] != StepState::Failed,
        forall|k: nat| 0 < k <= looks ==> (#[trigger] after(plan.handler@, failed, control, k) matches Some(at)
            && at < states.len() && states[at as int] == StepState::Failed),
    ensures forall|n: nat| !#[trigger] recovers(plan, states, failed, control, n),
{
    assert forall|n: nat| !#[trigger] recovers(plan, states, failed, control, n) by {
        if recovers(plan, states, failed, control, n) && n > looks + 1 {
            assert(after(plan.handler@, failed, control, looks + 1) is Some);
        }
        if recovers(plan, states, failed, control, n) && after(plan.handler@, failed, control, looks + 1) is None {
            if n > looks { none_after(plan.handler@, failed, control, looks + 1, n); }
        }
    }
}

/// A serial region re-arms a step only between its body and its control step.
fn serial_owner(body: u16, failed: u16, control: u16) -> (out: bool)
    ensures out ==> body <= failed && failed < control, body <= failed && failed < control ==> out,
{
    rearm_bounds::owns_failure(body, failed, control)
}

} // verus!
