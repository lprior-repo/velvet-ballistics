use vstd::prelude::*;

#[path = "../../crates/vb_storage/src/recovery/types/unsupported.rs"]
mod production;

verus! {

pub fn resume_requires_every_component(state: production::RecoveryCannotResumeState) -> (out: bool)
    ensures
        out == (!state.slot_values && !state.slot_taint && !state.action_payloads
            && !state.pending_actions && !state.pending_timers && !state.pending_asks
            && !state.workflow_missing && !state.store_missing && !state.action_attempts_missing
            && !state.admission_missing && !state.collect_states_missing
            && !state.action_contracts_missing && !state.action_abi_digests_missing),
{
    state.is_resumable()
}

pub fn fully_supported_exactly_means_no_unsupported_dimensions(
    state: production::UnsupportedRecoveryState,
) -> (out: bool)
    ensures
        out == (!state.slot_values && !state.slot_taint && !state.action_payloads
            && !state.pending_actions),
{
    state.is_fully_supported()
}

pub fn union_supports_exactly_when_both_inputs_do(
    left: production::UnsupportedRecoveryState,
    right: production::UnsupportedRecoveryState,
) -> (out: bool)
    ensures
        out == (!left.slot_values && !left.slot_taint && !left.action_payloads
            && !left.pending_actions && !right.slot_values && !right.slot_taint
            && !right.action_payloads && !right.pending_actions),
{
    left.union(right).is_fully_supported()
}

pub fn union_never_clears_either_input(
    left: production::UnsupportedRecoveryState,
    right: production::UnsupportedRecoveryState,
) -> (out: production::UnsupportedRecoveryState)
    ensures
        (left.slot_values || right.slot_values) ==> out.slot_values,
        (left.slot_taint || right.slot_taint) ==> out.slot_taint,
        (left.action_payloads || right.action_payloads) ==> out.action_payloads,
        (left.pending_actions || right.pending_actions) ==> out.pending_actions,
{
    left.union(right)
}

} // verus!
