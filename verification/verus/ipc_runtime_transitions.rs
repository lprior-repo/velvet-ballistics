#[path = "../../crates/vb_runtime/src/shard/types/runtime_state.rs"]
pub mod runtime_state;

use runtime_state::{RuntimeEvent, RuntimeState};
use vstd::prelude::*;

verus! {

pub open spec fn target(event: RuntimeEvent) -> Option<RuntimeState> {
    if event == RuntimeEvent::Fail || event == RuntimeEvent::DriveFinished || event
        == RuntimeEvent::TerminalRemove {
        None
    } else if event == RuntimeEvent::Submit {
        Some(RuntimeState::Initial)
    } else if event == RuntimeEvent::Resume {
        Some(RuntimeState::Resuming)
    } else if event == RuntimeEvent::DriveContinue {
        Some(RuntimeState::Running)
    } else {
        Some(RuntimeState::Resumable)
    }
}

pub exec fn classify(event: RuntimeEvent) -> (out: (Option<RuntimeState>, bool, bool))
    ensures
        out.0 == target(event),
        out.0 != Some(RuntimeState::Failed),
        out.1 == out.0.is_none(),
        out.2 == (event == RuntimeEvent::AwaitAction || event == RuntimeEvent::AwaitTimer || event
            == RuntimeEvent::ResumeRollback),
        !(out.1 && out.2),
{
    (event.target(), event.is_terminal(), event.is_resumable())
}

pub exec fn resumable_after(event: RuntimeEvent) -> (out: bool)
    ensures
        out == (target(event) == Some(RuntimeState::Resumable)),
{
    match event.target() {
        Some(state) => state.is_resumable(),
        None => false,
    }
}

} // verus!
