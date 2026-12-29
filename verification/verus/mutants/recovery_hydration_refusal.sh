# Source inside the Verus mutation driver's isolated checkout.
kernel_mutant recovery_hydration_refusal vb_storage/src/recovery/hydrate/classify/recovery_hydration_refusal.rs \
    '    if resolved {' '    if !resolved {' 'invert resolved action refusal'
kernel_mutant recovery_hydration_refusal vb_storage/src/recovery/hydrate/classify/recovery_hydration_refusal.rs \
    '    if state.is_resumable() {' '    if state.is_resumable() || state.pending_timers {' 'allow pending timer to resume'
caller_mutant vb_storage/src/recovery/hydrate/accounting.rs \
    'tracker.is_resolved(action, step),' 'false,' reject_resolved_action 'discard action resolution evidence'
caller_mutant vb_storage/src/recovery/hydrate/classify.rs \
    'reason: String::from(state.unsupported_reason()),' 'reason: String::from("resumable"),' reject_if_cannot_resume 'misreport blocked run as resumable'
