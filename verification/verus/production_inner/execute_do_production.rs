// at crates/vb_runtime/src/engine/action/mod.rs:20-110 as a pure decision fn so
//     crates/vb_runtime/src/engine/action/mod.rs:20-110.
//     crates/vb_core/src/value/taint.rs:16-22.
//     crates/vb_core/src/action/contract.rs:6-13.
//     crates/vb_core/src/action/payload.rs:135-141.
// DRIFT POLICY: `crates/vb_runtime/src/engine/action/mod.rs:20-110`
//                                          at crates/vb_runtime/src/engine/action/mod.rs:20-110
//                                          at crates/vb_core/src/value/taint.rs:16-22
//                                          at crates/vb_core/src/action/contract.rs:6-13
//                                          at crates/vb_core/src/action/payload.rs:135-141
#![forbid(unsafe_code)]
#![allow(dead_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

pub enum SpecOutcomeKind {
    OkAwaitingAction,
    ErrCapabilityDenied,
    ErrTaintViolation,
    ErrUnknownAction,
    ErrCore,
}

// (Ready, Suspended, Failed) at crates/vb_core/src/action/payload.rs:135-141.
pub enum SpecActionOutcomeKind {
    Ready,
    Suspended,
    Failed,
}

impl SpecActionOutcomeKind {
    pub const fn discriminant(self) -> u8 {
        match self {
            SpecActionOutcomeKind::Ready => 0,
            SpecActionOutcomeKind::Suspended => 1,
            SpecActionOutcomeKind::Failed => 2,
        }
    }
}

#[cfg_attr(verus_keep_ghost, verifier::external)]
pub fn execute_do_pure_decision(
    _run_id: u64,
    _step: u32,
    _action: u32,
    _input: u32,
    _seq: u64,
    input_taint_disc: u8,
    contract_id: u32,
    contract_idempotency_disc: u8,
    registry_action_match: bool,
    all_required_caps_granted: bool,
    _retry_max_attempts: u16,
    read_taint_failed: bool,
    output_taint_cleanable_from_tainted: bool,
) -> SpecOutcomeKind {
    if !registry_action_match {
        return SpecOutcomeKind::ErrUnknownAction;
    }

    if read_taint_failed {
        return SpecOutcomeKind::ErrCore;
    }

    if contract_idempotency_disc == 0 && input_taint_disc != 0 {
        return SpecOutcomeKind::ErrTaintViolation;
    }

    if !all_required_caps_granted {
        return SpecOutcomeKind::ErrCapabilityDenied;
    }

    if output_taint_cleanable_from_tainted {
        return SpecOutcomeKind::ErrTaintViolation;
    }

    let _ = contract_id;

    SpecOutcomeKind::OkAwaitingAction
}

pub fn spec_propagate_action_taint(contract_idempotency_disc: u8, input_taint_disc: u8) -> bool {
    input_taint_disc != 0
}

// `#[non_exhaustive] ActionOutcome` at crates/vb_core/src/action/payload.rs:135-141.
pub const fn spec_action_outcome_kind_valid(kind: SpecActionOutcomeKind) -> bool {
    matches!(
        kind,
        SpecActionOutcomeKind::Ready
            | SpecActionOutcomeKind::Suspended
            | SpecActionOutcomeKind::Failed
    )
}


// at crates/vb_runtime/src/engine/action/mod.rs:133-159.
#[cfg_attr(verus_keep_ghost, verifier::external)]
pub fn execute_do_without_contract_pure_decision(input_taint_disc: u8) -> SpecOutcomeKind {
    if input_taint_disc != 0 {
        SpecOutcomeKind::ErrTaintViolation
    } else {
        SpecOutcomeKind::ErrCapabilityDenied
    }
}

// at crates/vb_runtime/src/engine/action/mod.rs:162-172.
#[cfg_attr(verus_keep_ghost, verifier::external)]
pub const fn execute_retry_check_pure_decision(
    current_attempt: u16,
    max_attempts: u16,
    body: u32,
    exhausted: u32,
) -> u32 {
    if current_attempt < max_attempts {
        body
    } else {
        exhausted
    }
}

// at crates/vb_runtime/src/engine/action/mod.rs:175-182.
#[cfg_attr(verus_keep_ghost, verifier::external)]
pub const fn execute_error_handler_pure_decision(
    failure_retry_policy_disc: u8,
    failure_code_disc: u8,
    handler: u32,
    body: u32,
) -> u32 {
    if failure_retry_policy_disc == 0 || failure_code_disc != 255 {
        handler
    } else {
        body
    }
}

// at crates/vb_runtime/src/engine/action/mod.rs:189-222.
pub enum SpecResumeKind {
    Continue,
    AwaitingAction,
    ErrRetryExhausted,
    ErrUnsupportedPrimitive,
    ErrInternalInvariantViolation,
}

#[cfg_attr(verus_keep_ghost, verifier::external)]
pub const fn resume_action_outcome_pure_decision(
    outcome_disc: u8,
    attempt: u16,
    capacity: u16,
    retry_policy_disc: u8,
    side_effect_is_none: bool,
    retry_safety_disc: u8,
    seq_would_overflow: bool,
    attempt_would_overflow: bool,
) -> SpecResumeKind {
    match outcome_disc {
        0 => SpecResumeKind::Continue,
        1 => SpecResumeKind::AwaitingAction,
        2 => {
            if retry_policy_disc != 0
                || (!side_effect_is_none && retry_safety_disc != 0 && retry_safety_disc != 1)
            {
                SpecResumeKind::ErrUnsupportedPrimitive
            } else if attempt >= capacity {
                SpecResumeKind::ErrRetryExhausted
            } else if seq_would_overflow || attempt_would_overflow {
                SpecResumeKind::ErrInternalInvariantViolation
            } else {
                SpecResumeKind::AwaitingAction
            }
        }
        _ => SpecResumeKind::ErrInternalInvariantViolation,
    }
}

// at crates/vb_runtime/src/engine/action/mod.rs:254-256.
// crates/vb_core/src/action/ticket.rs:44-59. The four scalar inputs
#[cfg_attr(verus_keep_ghost, verifier::external)]
pub fn compute_idempotency_key_pure(run: u64, run_attempt: u16, seq: u64, action: u16) -> u128 {
    let run_part = u128::from(run);
    let attempt_part = u128::from(run_attempt);
    let seq_part = u128::from(seq);
    let action_part = u128::from(action);
    run_part
        .wrapping_mul(0x6c62272e07bb0143_u128)
        .wrapping_add(attempt_part)
        .wrapping_mul(0x3b4f1a5b6c2d8e7f_u128)
        .wrapping_add(seq_part)
        .wrapping_mul(0x5bd1e9956c7b4d3a_u128)
        .wrapping_add(action_part)
}

// at crates/vb_runtime/src/engine/action/mod.rs:259-264.
#[cfg_attr(verus_keep_ghost, verifier::external)]
pub const fn resolve_contract_pure_decision(id_at_index_match: bool) -> bool {
    id_at_index_match
}
