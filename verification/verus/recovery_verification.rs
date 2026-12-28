#[path = "../../crates/vb_storage/src/recovery/types/cannot_resume_reason.rs"]
mod cannot_resume_reason;
#[path = "../../crates/vb_storage/src/recovery/types/unsupported.rs"]
mod unsupported;

use cannot_resume_reason::CannotResumeClass;
use unsupported::RecoveryCannotResumeState;
use vstd::prelude::*;

verus! {

spec fn rank(class: CannotResumeClass) -> int {
    match class {
        CannotResumeClass::SlotValues => 0,
        CannotResumeClass::SlotTaint => 1,
        CannotResumeClass::ActionPayloads => 2,
        CannotResumeClass::PendingActions => 3,
        CannotResumeClass::PendingTimers => 4,
        CannotResumeClass::PendingAsks => 5,
        CannotResumeClass::WorkflowMissing => 6,
        CannotResumeClass::StoreMissing => 7,
        CannotResumeClass::ActionAttemptsMissing => 8,
        CannotResumeClass::AdmissionMissing => 9,
        CannotResumeClass::CollectStatesMissing => 10,
        CannotResumeClass::ActionContractsMissing => 11,
        CannotResumeClass::ActionAbiDigestsMissing => 12,
    }
}

spec fn holds(state: RecoveryCannotResumeState, class: CannotResumeClass) -> bool {
    match class {
        CannotResumeClass::SlotValues => state.slot_values,
        CannotResumeClass::SlotTaint => state.slot_taint,
        CannotResumeClass::ActionPayloads => state.action_payloads,
        CannotResumeClass::PendingActions => state.pending_actions,
        CannotResumeClass::PendingTimers => state.pending_timers,
        CannotResumeClass::PendingAsks => state.pending_asks,
        CannotResumeClass::WorkflowMissing => state.workflow_missing,
        CannotResumeClass::StoreMissing => state.store_missing,
        CannotResumeClass::ActionAttemptsMissing => state.action_attempts_missing,
        CannotResumeClass::AdmissionMissing => state.admission_missing,
        CannotResumeClass::CollectStatesMissing => state.collect_states_missing,
        CannotResumeClass::ActionContractsMissing => state.action_contracts_missing,
        CannotResumeClass::ActionAbiDigestsMissing => state.action_abi_digests_missing,
    }
}

/// A run is called resumable exactly when no reason against it is found, and
/// the reason that is reported is true and is the first true one.
pub(crate) fn resume_verdict(state: RecoveryCannotResumeState) -> (out: (bool, Option<CannotResumeClass>))
    ensures
        out.0 == (out.1 is None),
        out.0 == forall|class: CannotResumeClass| !holds(state, class),
        out.1 matches Some(found) ==> holds(state, found)
            && forall|class: CannotResumeClass| rank(class) < rank(found) ==> !(#[trigger] holds(state, class)),
{
    let resumable = state.is_resumable();
    let class = state.priority_class();
    assert(class matches Some(found) ==> holds(state, found));
    assert(!holds(state, CannotResumeClass::SlotValues) == !state.slot_values);
    assert(!holds(state, CannotResumeClass::SlotTaint) == !state.slot_taint);
    assert(!holds(state, CannotResumeClass::ActionPayloads) == !state.action_payloads);
    assert(!holds(state, CannotResumeClass::PendingActions) == !state.pending_actions);
    assert(!holds(state, CannotResumeClass::PendingTimers) == !state.pending_timers);
    assert(!holds(state, CannotResumeClass::PendingAsks) == !state.pending_asks);
    assert(!holds(state, CannotResumeClass::WorkflowMissing) == !state.workflow_missing);
    assert(!holds(state, CannotResumeClass::StoreMissing) == !state.store_missing);
    assert(!holds(state, CannotResumeClass::ActionAttemptsMissing) == !state.action_attempts_missing);
    assert(!holds(state, CannotResumeClass::AdmissionMissing) == !state.admission_missing);
    assert(!holds(state, CannotResumeClass::CollectStatesMissing) == !state.collect_states_missing);
    assert(!holds(state, CannotResumeClass::ActionContractsMissing) == !state.action_contracts_missing);
    assert(!holds(state, CannotResumeClass::ActionAbiDigestsMissing) == !state.action_abi_digests_missing);
    (resumable, class)
}

}
