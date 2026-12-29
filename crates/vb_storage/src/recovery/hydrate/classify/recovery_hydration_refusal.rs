#![forbid(unsafe_code)]

use super::RecoveryCannotResumeState;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

// Keep the exact evidence needed to construct the public error on refusal.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if resolved { Err((action, step)) } else { Ok(()) }),
))]
pub(crate) fn check_action<A, S>(resolved: bool, action: A, step: S) -> Result<(), (A, S)> {
    if resolved {
        Err((action, step))
    } else {
        Ok(())
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if state.slot_values || state.slot_taint || state.action_payloads
        || state.pending_actions || state.pending_timers || state.pending_asks
        || state.workflow_missing || state.store_missing || state.action_attempts_missing
        || state.admission_missing || state.collect_states_missing
        || state.action_contracts_missing || state.action_abi_digests_missing {
        Err((run, state))
    } else { Ok(()) }),
))]
pub(crate) fn check_resume<R>(
    run: R,
    state: RecoveryCannotResumeState,
) -> Result<(), (R, RecoveryCannotResumeState)> {
    if state.is_resumable() {
        Ok(())
    } else {
        Err((run, state))
    }
}
