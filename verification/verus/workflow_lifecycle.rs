#[path = "../../crates/vb_core/src/workflow/lifecycle_policy.rs"]
mod lifecycle_policy;

use lifecycle_policy::{LifecycleCommand, LifecycleState};
use vstd::prelude::*;

verus! {

pub fn terminal_commands(state: LifecycleState, commands: &[LifecycleCommand]) -> (any: bool)
    requires matches!(state, LifecycleState::Cancelled | LifecycleState::Completed),
    ensures !any,
{
    let mut i = 0usize;
    while i < commands.len()
        invariant i <= commands.len(), matches!(state, LifecycleState::Cancelled | LifecycleState::Completed),
        decreases commands.len() - i,
    {
        if lifecycle_policy::permits(state, commands[i]) { return true; }
        i += 1;
    }
    false
}

pub fn resume_never_writes_a_journal_row(state: LifecycleState) -> (allowed: bool)
    ensures !allowed,
{
    lifecycle_policy::permits(state, LifecycleCommand::Resume)
}

pub fn retry_excludes_cancel(state: LifecycleState) -> (both: bool)
    ensures !both,
{
    lifecycle_policy::permits(state, LifecycleCommand::Retry)
        && lifecycle_policy::permits(state, LifecycleCommand::Cancel)
}

} // verus!
