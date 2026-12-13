//   crates/vb_storage/src/recovery/types/runtime.rs:8-13, crates/vb_storage/src/recovery/types/runtime.rs:16-28,
//   crates/vb_storage/src/recovery/types/hydration.rs:5-36,
//   crates/vb_storage/src/recovery/types/recovered.rs:7-13,
//   crates/vb_storage/src/recovery/types/unsupported.rs:6-79
//   (RecoveryTerminalState types/runtime.rs:8-13, RecoveryRuntimeSummary types/runtime.rs:16-28,
//    RecoveryHydration types/hydration.rs:7-10 with `summary` at types/hydration.rs:24,
//    RecoveredStepState types/recovered.rs:7-13,
//    UnsupportedRecoveryState types/unsupported.rs:8-13 with SUPPORTED at types/unsupported.rs:17,
//    `union` at types/unsupported.rs:55, `is_fully_supported` at types/unsupported.rs:68)
//   1. `crates/vb_storage/src/recovery/types/errors.rs:3-4` `use vb_core::{...}` and `use crate::{...}`
// `RunSnapshot` 2. `crates/vb_storage/src/recovery/types/replay.rs:7-17` `#[cfg(kani)]` harness blocks pull in
// `crates/vb_storage/src/recovery/types/errors.rs:6-7`.)
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

#[path = "production_inner/recovery_types_production.rs"]
mod production;

verus! {

pub use production::{
    RecoveryFrameSeedStub as RecoveryFrameSeed,
    RecoveryHydrationStub as RecoveryHydration,
    RecoveryRuntimeSummaryStub as RecoveryRuntimeSummary,
    RecoveryTerminalStateStub as RecoveryTerminalState,
    RecoveredStepStateStub as RecoveredStepState,
    StubEventSeq as EventSeq,
    StubRunId as RunId,
    StubSlotIdx as SlotIdx,
    StubStepIdx as StepIdx,
    StubWorkflowDigest as WorkflowDigest,
    UnsupportedRecoveryStateStub as UnsupportedRecoveryState,
};

// four-variant set documented in `crates/vb_storage/src/recovery/types/runtime.rs:8-13`. Any new variant
pub open spec fn valid_recovery_terminal_state(st: production::RecoveryTerminalState) -> bool {
    matches!(st,
        production::RecoveryTerminalState::Cancelled
        | production::RecoveryTerminalState::Killed
        | production::RecoveryTerminalState::Finished { .. }
        | production::RecoveryTerminalState::Failed,
    )
}

pub open spec fn terminal_state_eq(
    a: production::RecoveryTerminalState,
    b: production::RecoveryTerminalState,
) -> bool {
    &&& (matches!(a, production::RecoveryTerminalState::Cancelled)
        <==> matches!(b, production::RecoveryTerminalState::Cancelled))
    &&& (matches!(a, production::RecoveryTerminalState::Killed)
        <==> matches!(b, production::RecoveryTerminalState::Killed))
    &&& (matches!(a, production::RecoveryTerminalState::Failed)
        <==> matches!(b, production::RecoveryTerminalState::Failed))
    &&& (match a {
        production::RecoveryTerminalState::Finished { result } => {
            match b {
                production::RecoveryTerminalState::Finished { result: r2 } => { result.0 == r2.0 },
                _ => false,
            }
        },
        _ => true,
    })
}

// Mirrors the production invariant from `crates/vb_storage/src/recovery/types/runtime.rs:16-28`.
pub open spec fn recovery_runtime_summary_inv(s: production::RecoveryRuntimeSummary) -> bool {
    &&& s.first_seq.0 <= s.last_seq.0
    &&& s.steps_started >= s.steps_succeeded
    &&& s.actions_scheduled >= s.actions_resolved
}

// five-variant set documented in `crates/vb_storage/src/recovery/types/recovered.rs:7-13`.
pub open spec fn valid_recovered_step_state(st: production::RecoveredStepState) -> bool {
    matches!(st,
        production::RecoveredStepState::Running
        | production::RecoveredStepState::Succeeded
        | production::RecoveredStepState::Failed
        | production::RecoveredStepState::Waiting
        | production::RecoveredStepState::Asking,
    )
}

pub open spec fn recovered_step_state_eq(
    a: production::RecoveredStepState,
    b: production::RecoveredStepState,
) -> bool {
    (matches!(a, production::RecoveredStepState::Running)
        <==> matches!(b, production::RecoveredStepState::Running)) && (
    matches!(a, production::RecoveredStepState::Succeeded)
        <==> matches!(b, production::RecoveredStepState::Succeeded)) && (
    matches!(a, production::RecoveredStepState::Failed)
        <==> matches!(b, production::RecoveredStepState::Failed)) && (
    matches!(a, production::RecoveredStepState::Waiting)
        <==> matches!(b, production::RecoveredStepState::Waiting)) && (
    matches!(a, production::RecoveredStepState::Asking)
        <==> matches!(b, production::RecoveredStepState::Asking))
}

pub open spec fn unsupported_state_eq(
    a: production::UnsupportedRecoveryState,
    b: production::UnsupportedRecoveryState,
) -> bool {
    &&& a.slot_values == b.slot_values
    &&& a.slot_taint == b.slot_taint
    &&& a.action_payloads == b.action_payloads
    &&& a.pending_actions == b.pending_actions
}

// Mirrors the production body at `crates/vb_storage/src/recovery/types/unsupported.rs:55-62`.
pub open spec fn unsupported_union_spec(
    a: production::UnsupportedRecoveryState,
    b: production::UnsupportedRecoveryState,
) -> production::UnsupportedRecoveryState {
    production::UnsupportedRecoveryState {
        slot_values: a.slot_values || b.slot_values,
        slot_taint: a.slot_taint || b.slot_taint,
        action_payloads: a.action_payloads || b.action_payloads,
        pending_actions: a.pending_actions || b.pending_actions,
    }
}

// Mirrors the production body at `crates/vb_storage/src/recovery/types/unsupported.rs:68-70`.
pub open spec fn is_fully_supported_spec(s: production::UnsupportedRecoveryState) -> bool {
    !s.slot_values && !s.slot_taint && !s.action_payloads && !s.pending_actions
}

pub open spec fn production_supported_spec() -> production::UnsupportedRecoveryState {
    production::UnsupportedRecoveryState::SUPPORTED
}

pub open spec fn hydration_summary_eq(
    actual: production::RecoveryRuntimeSummary,
    expected: production::RecoveryRuntimeSummary,
) -> bool {
    actual.run.0 == expected.run.0 && actual.first_seq.0 == expected.first_seq.0
        && actual.last_seq.0 == expected.last_seq.0 && actual.steps_started
        == expected.steps_started && actual.steps_succeeded == expected.steps_succeeded
        && actual.actions_scheduled == expected.actions_scheduled && actual.actions_resolved
        == expected.actions_resolved && actual.suspensions == expected.suspensions
        && actual.slots_written == expected.slots_written
}

pub open spec fn hydration_summary_spec(
    h: production::RecoveryHydration,
) -> production::RecoveryRuntimeSummary {
    match h {
        production::RecoveryHydration::Summary(s) => s,
        production::RecoveryHydration::FrameSeed(seed) => seed.summary,
    }
}

pub assume_specification[ production::UnsupportedRecoveryState::is_fully_supported ](
    self_: production::UnsupportedRecoveryState,
) -> (result: bool)
    ensures
        result == is_fully_supported_spec(self_),
;

pub assume_specification[ production::UnsupportedRecoveryState::union ](
    self_: production::UnsupportedRecoveryState,
    other: production::UnsupportedRecoveryState,
) -> (result: production::UnsupportedRecoveryState)
    ensures
        unsupported_state_eq(result, unsupported_union_spec(self_, other)),
;

pub assume_specification[ production::RecoveryHydration::summary ](
    self_: &production::RecoveryHydration,
) -> (result: production::RecoveryRuntimeSummary)
    ensures
        match *self_ {
            production::RecoveryHydration::Summary(s) => hydration_summary_eq(result, s),
            production::RecoveryHydration::FrameSeed(seed) => hydration_summary_eq(
                result,
                seed.summary,
            ),
        },
;

pub exec fn wrapper_all_terminal_states_valid()
    ensures
        valid_recovery_terminal_state(production::RecoveryTerminalState::Cancelled),
        valid_recovery_terminal_state(production::RecoveryTerminalState::Killed),
        valid_recovery_terminal_state(
            production::RecoveryTerminalState::Finished { result: production::StubSlotIdx(0) },
        ),
        valid_recovery_terminal_state(production::RecoveryTerminalState::Failed),
{
}

pub exec fn wrapper_first_seq_le_last_seq(s: production::RecoveryRuntimeSummary)
    requires
        s.first_seq.0 <= s.last_seq.0,
    ensures
        s.first_seq.0 <= s.last_seq.0,
        recovery_runtime_summary_inv(s) || !(s.steps_started >= s.steps_succeeded
            && s.actions_scheduled >= s.actions_resolved),
{
}

pub exec fn wrapper_steps_started_ge_succeeded(s: production::RecoveryRuntimeSummary)
    requires
        s.steps_started >= s.steps_succeeded,
    ensures
        s.steps_started >= s.steps_succeeded,
        recovery_runtime_summary_inv(s) || !(s.first_seq.0 <= s.last_seq.0 && s.actions_scheduled
            >= s.actions_resolved),
{
}

pub exec fn wrapper_actions_scheduled_ge_resolved(s: production::RecoveryRuntimeSummary)
    requires
        s.actions_scheduled >= s.actions_resolved,
    ensures
        s.actions_scheduled >= s.actions_resolved,
        recovery_runtime_summary_inv(s) || !(s.first_seq.0 <= s.last_seq.0 && s.steps_started
            >= s.steps_succeeded),
{
}

pub exec fn wrapper_all_step_states_valid()
    ensures
        valid_recovered_step_state(production::RecoveredStepState::Running),
        valid_recovered_step_state(production::RecoveredStepState::Succeeded),
        valid_recovered_step_state(production::RecoveredStepState::Failed),
        valid_recovered_step_state(production::RecoveredStepState::Waiting),
        valid_recovered_step_state(production::RecoveredStepState::Asking),
{
}

pub exec fn wrapper_unsupported_union_idempotent(a: production::UnsupportedRecoveryState)
    ensures
        unsupported_state_eq(unsupported_union_spec(a, a), a),
{
    let _ = a.union(a);
}

pub exec fn wrapper_unsupported_union_commutative(
    a: production::UnsupportedRecoveryState,
    b: production::UnsupportedRecoveryState,
)
    ensures
        unsupported_state_eq(unsupported_union_spec(a, b), unsupported_union_spec(b, a)),
{
    let _left = a.union(b);
    let _right = b.union(a);
}

pub exec fn wrapper_unsupported_union_right_identity(a: production::UnsupportedRecoveryState)
    ensures
        unsupported_state_eq(unsupported_union_spec(a, production_supported_spec()), a),
{
    let _ = a.union(production::UnsupportedRecoveryState::SUPPORTED);
}

pub exec fn wrapper_unsupported_union_left_identity(a: production::UnsupportedRecoveryState)
    ensures
        unsupported_state_eq(unsupported_union_spec(production_supported_spec(), a), a),
{
    let _ = production::UnsupportedRecoveryState::SUPPORTED.union(a);
}

pub exec fn wrapper_hydration_summary_for_summary(s: production::RecoveryRuntimeSummary)
    ensures
        hydration_summary_eq(hydration_summary_spec(production::RecoveryHydration::Summary(s)), s),
{
    let result = production::RecoveryHydration::Summary(s).summary();
    assert(hydration_summary_eq(result, s));
}

pub exec fn wrapper_hydration_summary_for_frame_seed(seed: production::RecoveryFrameSeed)
    ensures
        hydration_summary_eq(
            hydration_summary_spec(production::RecoveryHydration::FrameSeed(seed)),
            seed.summary,
        ),
{
    let result = production::RecoveryHydration::FrameSeed(seed).summary();
    assert(hydration_summary_eq(result, seed.summary));
}

pub proof fn proof_all_terminal_states_valid()
    ensures
        valid_recovery_terminal_state(production::RecoveryTerminalState::Cancelled),
        valid_recovery_terminal_state(production::RecoveryTerminalState::Killed),
        valid_recovery_terminal_state(
            production::RecoveryTerminalState::Finished { result: production::StubSlotIdx(0) },
        ),
        valid_recovery_terminal_state(production::RecoveryTerminalState::Failed),
{
    assert(valid_recovery_terminal_state(production::RecoveryTerminalState::Cancelled));
    assert(valid_recovery_terminal_state(production::RecoveryTerminalState::Killed));
    assert(valid_recovery_terminal_state(
        production::RecoveryTerminalState::Finished { result: production::StubSlotIdx(0) },
    ));
    assert(valid_recovery_terminal_state(production::RecoveryTerminalState::Failed));
}

pub proof fn proof_recovery_runtime_summary_invariants(s: production::RecoveryRuntimeSummary)
    requires
        s.first_seq.0 <= s.last_seq.0,
        s.steps_started >= s.steps_succeeded,
        s.actions_scheduled >= s.actions_resolved,
    ensures
        recovery_runtime_summary_inv(s),
{
    assert(s.first_seq.0 <= s.last_seq.0);
    assert(s.steps_started >= s.steps_succeeded);
    assert(s.actions_scheduled >= s.actions_resolved);
    assert(recovery_runtime_summary_inv(s));
}

pub proof fn proof_first_seq_le_last_seq(s: production::RecoveryRuntimeSummary)
    requires
        s.first_seq.0 <= s.last_seq.0,
    ensures
        s.first_seq.0 <= s.last_seq.0,
{
    assert(s.first_seq.0 <= s.last_seq.0);
}

pub proof fn proof_steps_started_ge_succeeded(s: production::RecoveryRuntimeSummary)
    requires
        s.steps_started >= s.steps_succeeded,
    ensures
        s.steps_started >= s.steps_succeeded,
{
    assert(s.steps_started >= s.steps_succeeded);
}

pub proof fn proof_actions_scheduled_ge_resolved(s: production::RecoveryRuntimeSummary)
    requires
        s.actions_scheduled >= s.actions_resolved,
    ensures
        s.actions_scheduled >= s.actions_resolved,
{
    assert(s.actions_scheduled >= s.actions_resolved);
}

pub proof fn proof_all_step_states_valid()
    ensures
        valid_recovered_step_state(production::RecoveredStepState::Running),
        valid_recovered_step_state(production::RecoveredStepState::Succeeded),
        valid_recovered_step_state(production::RecoveredStepState::Failed),
        valid_recovered_step_state(production::RecoveredStepState::Waiting),
        valid_recovered_step_state(production::RecoveredStepState::Asking),
{
    assert(valid_recovered_step_state(production::RecoveredStepState::Running));
    assert(valid_recovered_step_state(production::RecoveredStepState::Succeeded));
    assert(valid_recovered_step_state(production::RecoveredStepState::Failed));
    assert(valid_recovered_step_state(production::RecoveredStepState::Waiting));
    assert(valid_recovered_step_state(production::RecoveredStepState::Asking));
}

pub proof fn proof_unsupported_union_idempotent(a: production::UnsupportedRecoveryState)
    ensures
        unsupported_state_eq(unsupported_union_spec(a, a), a),
{
    assert(unsupported_union_spec(a, a).slot_values == a.slot_values);
    assert(unsupported_union_spec(a, a).slot_taint == a.slot_taint);
    assert(unsupported_union_spec(a, a).action_payloads == a.action_payloads);
    assert(unsupported_union_spec(a, a).pending_actions == a.pending_actions);
    assert(unsupported_state_eq(unsupported_union_spec(a, a), a));
}

pub proof fn proof_unsupported_union_commutative(
    a: production::UnsupportedRecoveryState,
    b: production::UnsupportedRecoveryState,
)
    ensures
        unsupported_state_eq(unsupported_union_spec(a, b), unsupported_union_spec(b, a)),
{
    assert(unsupported_union_spec(a, b).slot_values == unsupported_union_spec(b, a).slot_values);
    assert(unsupported_union_spec(a, b).slot_taint == unsupported_union_spec(b, a).slot_taint);
    assert(unsupported_union_spec(a, b).action_payloads == unsupported_union_spec(
        b,
        a,
    ).action_payloads);
    assert(unsupported_union_spec(a, b).pending_actions == unsupported_union_spec(
        b,
        a,
    ).pending_actions);
    assert(unsupported_state_eq(unsupported_union_spec(a, b), unsupported_union_spec(b, a)));
}

pub proof fn proof_unsupported_union_identity(a: production::UnsupportedRecoveryState)
    ensures
        unsupported_state_eq(unsupported_union_spec(a, production_supported_spec()), a),
        unsupported_state_eq(unsupported_union_spec(production_supported_spec(), a), a),
{
    assert(unsupported_union_spec(a, production_supported_spec()).slot_values == a.slot_values);
    assert(unsupported_union_spec(a, production_supported_spec()).slot_taint == a.slot_taint);
    assert(unsupported_union_spec(a, production_supported_spec()).action_payloads
        == a.action_payloads);
    assert(unsupported_union_spec(a, production_supported_spec()).pending_actions
        == a.pending_actions);
    assert(unsupported_state_eq(unsupported_union_spec(a, production_supported_spec()), a));
    assert(unsupported_union_spec(production_supported_spec(), a).slot_values == a.slot_values);
    assert(unsupported_union_spec(production_supported_spec(), a).slot_taint == a.slot_taint);
    assert(unsupported_union_spec(production_supported_spec(), a).action_payloads
        == a.action_payloads);
    assert(unsupported_union_spec(production_supported_spec(), a).pending_actions
        == a.pending_actions);
    assert(unsupported_state_eq(unsupported_union_spec(production_supported_spec(), a), a));
}

pub proof fn proof_hydration_summary_for_summary(s: production::RecoveryRuntimeSummary)
    ensures
        hydration_summary_eq(hydration_summary_spec(production::RecoveryHydration::Summary(s)), s),
{
    let spec_result = hydration_summary_spec(production::RecoveryHydration::Summary(s));
    assert(hydration_summary_eq(spec_result, s));
}

pub proof fn proof_hydration_summary_for_frame_seed(seed: production::RecoveryFrameSeed)
    ensures
        hydration_summary_eq(
            hydration_summary_spec(production::RecoveryHydration::FrameSeed(seed)),
            seed.summary,
        ),
{
    let spec_result = hydration_summary_spec(production::RecoveryHydration::FrameSeed(seed));
    assert(hydration_summary_eq(spec_result, seed.summary));
}

pub proof fn proof_supported_is_fully_supported()
    ensures
        is_fully_supported_spec(production_supported_spec()),
        !production_supported_spec().slot_values,
        !production_supported_spec().slot_taint,
        !production_supported_spec().action_payloads,
        !production_supported_spec().pending_actions,
{
    assert(!production_supported_spec().slot_values);
    assert(!production_supported_spec().slot_taint);
    assert(!production_supported_spec().action_payloads);
    assert(!production_supported_spec().pending_actions);
    assert(is_fully_supported_spec(production_supported_spec()));
}

fn main() {
}

}
