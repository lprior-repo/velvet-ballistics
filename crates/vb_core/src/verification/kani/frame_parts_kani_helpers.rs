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

// Accessors look up a single cell. Generate the backing slice directly so
// every representable length is covered without unrolling initialization.
pub(crate) fn arbitrary_slot_frame() -> RunFrame {
    let cells = kani::arbitrary::any_vec_unbounded::<SlotCell>();
    // RunFrame::new takes a u16 slot_count and allocates exactly that many cells.
    kani::assume(cells.len() <= usize::from(u16::MAX));
    let mut frame = match RunFrame::new(RunId::new(1), StepIdx::ZERO, 1, 0) {
        Ok(frame) => frame,
        Err(_) => panic!("valid single-step frame rejected"),
    };
    frame.slot_count = cells.len() as u16;
    frame.cells = cells.into_boxed_slice();
    frame
}
