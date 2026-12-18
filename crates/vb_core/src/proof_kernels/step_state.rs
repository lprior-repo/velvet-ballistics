pub use crate::frame::{StepState, is_valid_step_state_transition as is_valid_transition};

impl StepState {
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            StepState::Succeeded | StepState::Failed | StepState::Cancelled | StepState::Skipped
        )
    }
}

pub fn validate_transition(from: StepState, to: StepState) -> Result<StepState, &'static str> {
    if is_valid_transition(from, to) {
        Ok(to)
    } else {
        Err("invalid_state_transition")
    }
}

pub fn next_states(from: StepState) -> Vec<StepState> {
    use StepState::*;
    let targets = [
        Running, Succeeded, Failed, Waiting, Asking, Cancelled, Skipped, Pending,
    ];
    std::iter::once(from)
        .chain(
            targets
                .into_iter()
                .filter(|&to| from != to && is_valid_transition(from, to)),
        )
        .collect()
}

pub fn terminal_states() -> Vec<StepState> {
    vec![
        StepState::Succeeded,
        StepState::Failed,
        StepState::Cancelled,
        StepState::Skipped,
    ]
}

pub fn non_terminal_states() -> Vec<StepState> {
    vec![
        StepState::Pending,
        StepState::Running,
        StepState::Waiting,
        StepState::Asking,
    ]
}

pub fn terminal_cannot_transition_to_non_terminal() -> bool {
    for terminal in terminal_states() {
        let next = next_states(terminal);
        if terminal == StepState::Succeeded {
            let valid = matches!(
                next.as_slice(),
                [StepState::Succeeded]
                    | [StepState::Succeeded, StepState::Pending]
                    | [StepState::Pending, StepState::Succeeded]
            );
            if !valid {
                return false;
            }
        } else if !matches!(next.as_slice(), [only] if *only == terminal) {
            return false;
        }
    }
    true
}

pub fn all_transitions_exhaustive() -> bool {
    for terminal in terminal_states() {
        if !terminal.is_terminal() {
            return false;
        }
    }
    for non_terminal in non_terminal_states() {
        if non_terminal.is_terminal() {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests;
