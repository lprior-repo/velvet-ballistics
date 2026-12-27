fn validate_transition_inline(current: StepState, new: StepState) -> bool {
    is_valid_step_state_transition(current, new)
}

fn step_state_from_u8(v: u8) -> StepState {
    match v % 8 {
        0 => StepState::Pending,
        1 => StepState::Running,
        2 => StepState::Succeeded,
        3 => StepState::Failed,
        4 => StepState::Skipped,
        5 => StepState::Waiting,
        6 => StepState::Asking,
        _ => StepState::Cancelled,
    }
}

// frame.rs otherwise loads these proofs only for the unit-test target.
#[cfg(not(test))]
#[path = "../../frame/tests_and_verification.rs"]
mod tests_and_verification;
