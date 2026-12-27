const CALLS: [&str; 3] = ["attempt_kernel::or_first", "attempt_kernel::is_stale", "attempt_kernel::steps_back"];

#[path = "crates/vb_storage/src/recovery/replay/attempt.rs"]
mod attempt {
pub const fn replay_attempt_or_default(attempt: Option<u16>) -> u16 {
    attempt_kernel::or_first(attempt)
}

pub const fn replay_attempt_is_current(attempt: Option<u16>, max_attempt: u16) -> bool {
    !attempt_kernel::is_stale(attempt, max_attempt)
}

pub const fn replay_attempt_is_stale(attempt: Option<u16>, max_attempt: u16) -> bool {
    attempt_kernel::is_stale(attempt, max_attempt)
}

pub const fn replay_step_order_diverges(previous: Option<StepIdx>, current: StepIdx) -> bool {
    let previous = match previous {
        Some(step) => Some(step.get()),
        None => None,
    };
    attempt_kernel::steps_back(previous, current.get())
}

pub fn replay_event_is_stale_state_effect(event: &JournalEvent, max_attempt: u16) -> bool {
    replay_event_has_state_effect(event) && replay_attempt_is_stale(event.attempt(), max_attempt)
}

}
