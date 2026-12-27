mod frame_marks;
pub use frame_marks::transition as frame;

#[path = "../../crates/vb_core/src/engine/signals/handler_chain.rs"]
mod handler_chain;

use frame::StepState;
use handler_chain::ChainStep;
use vstd::prelude::*;

verus! {

pub fn step(owned: bool, handler: StepState) -> (out: ChainStep)
    ensures
        out == ChainStep::Recovered <==> (owned && handler == StepState::Succeeded),
        out == ChainStep::Follow <==> (owned && handler == StepState::Failed),
        !owned ==> out == ChainStep::Unrecovered,
{
    handler_chain::chain_step(owned, handler)
}
} // verus!
