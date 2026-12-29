#![forbid(unsafe_code)]

use crate::ids::RunId;

pub use super::lifecycle_policy::{LifecycleCommand, LifecycleState};

impl LifecycleState {
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Cancelled | Self::Completed)
    }
}

#[must_use]
pub const fn check_lifecycle_transition(state: LifecycleState, cmd: LifecycleCommand) -> bool {
    super::lifecycle_policy::permits(state, cmd)
}

#[derive(Debug, Clone)]
pub struct RunState {
    pub lifecycle: LifecycleState,
    pub run_id: RunId,
}

impl RunState {
    #[must_use]
    pub const fn is_terminal(&self) -> bool {
        self.lifecycle.is_terminal()
    }
}

#[cfg(kani)]
#[kani::proof]
fn workflow_commands() {
    use LifecycleCommand::*;
    use LifecycleState::*;
    let state = match kani::any::<u8>() {
        0 => Pending,
        1 => Active,
        2 => WaitingAnswer,
        3 => Cancelled,
        4 => Completed,
        _ => Failed,
    };
    let command = match kani::any::<u8>() {
        0 => Cancel,
        1 => Resume,
        2 => Retry,
        _ => Answer,
    };
    let permitted = check_lifecycle_transition(state, command);
    let allowed = match command {
        Cancel => matches!(state, Active | WaitingAnswer),
        // The journal command cannot resume an active run (duplicate),
        // answer a question, or reopen a terminal run. Driving is separate.
        Resume => false,
        Answer => state == WaitingAnswer,
        Retry => state == Failed,
    };
    kani::assert(
        permitted == allowed,
        "workflow command matches lifecycle authority",
    );
    kani::assert(
        state.is_terminal() == matches!(state, Cancelled | Completed),
        "terminal lifecycle classification",
    );
    kani::assert(
        !state.is_terminal() || !permitted,
        "terminal workflow rejects every command",
    );
    kani::cover!(
        state == Cancelled && command == Resume && !permitted,
        "workflow refuses cancelled resume"
    );
    kani::cover!(command == Retry && permitted, "failed workflow can retry");
    kani::cover!(
        command == Answer && permitted,
        "pending question can be answered"
    );
}

#[cfg(test)]
mod tests {
    use super::{
        LifecycleCommand::*, LifecycleState::*, RunId, RunState, check_lifecycle_transition,
    };

    #[test]
    fn terminal_states_and_accepted_commands() {
        for (lifecycle, terminal, allowed) in [
            (Pending, false, &[][..]),
            (Active, false, &[Cancel]),
            (WaitingAnswer, false, &[Cancel, Answer]),
            (Cancelled, true, &[]),
            (Completed, true, &[]),
            (Failed, false, &[Retry]),
        ] {
            let state = RunState {
                lifecycle,
                run_id: RunId::new(1),
            };
            assert_eq!(state.is_terminal(), terminal);
            for command in [Cancel, Resume, Retry, Answer] {
                assert_eq!(
                    check_lifecycle_transition(lifecycle, command),
                    allowed.contains(&command)
                );
            }
        }
    }
}
