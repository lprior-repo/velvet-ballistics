#![forbid(unsafe_code)]

/// A run is live suspended when either resumable boundary is armed.
pub(crate) const fn has_live_suspension(timer_armed: bool, ask_armed: bool) -> bool {
    timer_armed || ask_armed
}
