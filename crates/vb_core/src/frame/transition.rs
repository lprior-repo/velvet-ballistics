#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug, PartialEq, Eq, serde::Serialize))]
#[derive(Clone, Copy)]
#[non_exhaustive]
pub enum StepState {
    Pending,
    Running,
    Succeeded,
    Failed,
    Skipped,
    Waiting,
    Asking,
    Cancelled,
}

#[must_use]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == super::allowed(current, new),
))]
pub fn is_valid_step_state_transition(current: StepState, new: StepState) -> bool {
    use self::StepState::*;
    match current {
        Pending => matches!(
            new,
            Pending | Running | Succeeded | Failed | Cancelled | Skipped
        ),
        Running => !matches!(new, Pending),
        Succeeded => matches!(new, Succeeded | Pending),
        Failed => matches!(new, Failed),
        Skipped => matches!(new, Skipped),
        Waiting => matches!(new, Waiting | Running),
        Asking => matches!(new, Asking | Running),
        Cancelled => matches!(new, Cancelled),
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(accepted => ensures
    accepted == super::allowed(*old(current), new),
    *final(current) == (if accepted { new } else { *old(current) }),
))]
pub(super) fn mark(current: &mut StepState, new: StepState) -> bool {
    let accepted = is_valid_step_state_transition(*current, new);
    if accepted {
        *current = new;
    }
    accepted
}
