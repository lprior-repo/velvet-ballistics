#![forbid(unsafe_code)]

use vb_core::StepState;

/// Whether the driver can start the step a run stands on. The body of a concurrent for_each
/// is re-armed on entry, so there a succeeded step can start again.
pub(crate) const fn can_start(state: StepState, concurrent_body: bool) -> bool {
    match state {
        StepState::Pending => true,
        StepState::Succeeded => concurrent_body,
        _ => false,
    }
}
