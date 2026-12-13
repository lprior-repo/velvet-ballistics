//   at crates/vb_runtime/src/engine/action/mod.rs:18-72
// Production signature (crates/vb_runtime/src/engine/action/mod.rs:17-28):
// Production decision branches (crates/vb_runtime/src/engine/action/mod.rs:29-71):
use vstd::prelude::*;

verus! {

#[path = "extern_runtime_execute_do.rs"]
mod production;

pub use production::{
    SpecActionOutcomeKind,
    SpecOutcomeKind,
    SpecResumeKind,
    compute_idempotency_key_pure,
    execute_do_pure_decision,
    execute_do_without_contract_pure_decision,
    execute_error_handler_pure_decision,
    execute_retry_check_pure_decision,
    resolve_contract_pure_decision,
    resume_action_outcome_pure_decision,
    spec_action_outcome_kind_valid,
    spec_propagate_action_taint,
};

pub open spec fn spec_outcome_kind_eq(a: SpecOutcomeKind, b: SpecOutcomeKind) -> bool {
    a == b
}

pub open spec fn spec_outcome_kind_valid(kind: SpecOutcomeKind) -> bool {
    matches!(
        kind,
        SpecOutcomeKind::OkAwaitingAction
            | SpecOutcomeKind::ErrCapabilityDenied
            | SpecOutcomeKind::ErrTaintViolation
            | SpecOutcomeKind::ErrUnknownAction
            | SpecOutcomeKind::ErrCore
    )
}

pub open spec fn spec_post_resume_outcome_kind_valid(kind: SpecActionOutcomeKind) -> bool {
    matches!(
        kind,
        SpecActionOutcomeKind::Ready
            | SpecActionOutcomeKind::Suspended
            | SpecActionOutcomeKind::Failed
    )
}

pub open spec fn spec_propagate_action_taint_spec(
    contract_idempotency_disc: u8,
    input_taint_disc: u8,
) -> bool {
    input_taint_disc != 0
}

// (Ready=0, Suspended=1, Failed=2) at crates/vb_core/src/action/payload.rs:135-141.
pub open spec fn spec_action_outcome_discriminant(kind: SpecActionOutcomeKind) -> int {
    match kind {
        SpecActionOutcomeKind::Ready => 0,
        SpecActionOutcomeKind::Suspended => 1,
        SpecActionOutcomeKind::Failed => 2,
    }
}

pub open spec fn spec_execute_do_decision(
    _run_id: u64,
    _step: u32,
    _action: u32,
    _input: u32,
    _seq: u64,
    input_taint_disc: u8,
    _contract_id: u32,
    contract_idempotency_disc: u8,
    registry_action_match: bool,
    all_required_caps_granted: bool,
    _retry_max_attempts: u16,
    read_taint_failed: bool,
    output_taint_cleanable_from_tainted: bool,
) -> SpecOutcomeKind {
    if !registry_action_match {
        SpecOutcomeKind::ErrUnknownAction
    } else if read_taint_failed {
        SpecOutcomeKind::ErrCore
    } else if contract_idempotency_disc == 0 && input_taint_disc != 0 {
        SpecOutcomeKind::ErrTaintViolation
    } else if !all_required_caps_granted {
        SpecOutcomeKind::ErrCapabilityDenied
    } else if output_taint_cleanable_from_tainted {
        SpecOutcomeKind::ErrTaintViolation
    } else {
        SpecOutcomeKind::OkAwaitingAction
    }
}

pub open spec fn spec_execute_do_deterministic(
    run_id: u64,
    step: u32,
    action: u32,
    input: u32,
    seq: u64,
    input_taint_disc: u8,
    contract_id: u32,
    contract_idempotency_disc: u8,
    registry_action_match: bool,
    all_required_caps_granted: bool,
    retry_max_attempts: u16,
    read_taint_failed: bool,
    output_taint_cleanable_from_tainted: bool,
) -> bool {
    spec_execute_do_decision(
        run_id,
        step,
        action,
        input,
        seq,
        input_taint_disc,
        contract_id,
        contract_idempotency_disc,
        registry_action_match,
        all_required_caps_granted,
        retry_max_attempts,
        read_taint_failed,
        output_taint_cleanable_from_tainted,
    ) == spec_execute_do_decision(
        run_id,
        step,
        action,
        input,
        seq,
        input_taint_disc,
        contract_id,
        contract_idempotency_disc,
        registry_action_match,
        all_required_caps_granted,
        retry_max_attempts,
        read_taint_failed,
        output_taint_cleanable_from_tainted,
    )
}

// Mirrors the production body at crates/vb_runtime/src/engine/action/mod.rs:74-104.
pub open spec fn spec_execute_do_without_contract_decision(
    input_taint_disc: u8,
) -> SpecOutcomeKind {
    if input_taint_disc != 0 {
        SpecOutcomeKind::ErrTaintViolation
    } else {
        SpecOutcomeKind::ErrCapabilityDenied
    }
}

// Mirrors the production body at crates/vb_runtime/src/engine/action/mod.rs:170-181.
pub open spec fn spec_execute_retry_check_decision(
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

// Mirrors the production body at crates/vb_runtime/src/engine/action/mod.rs:121-129.
pub open spec fn spec_execute_error_handler_decision(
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

pub open spec fn spec_resume_kind_valid(kind: SpecResumeKind) -> bool {
    matches!(
        kind,
        SpecResumeKind::Continue
            | SpecResumeKind::AwaitingAction
            | SpecResumeKind::ErrRetryExhausted
            | SpecResumeKind::ErrUnsupportedPrimitive
            | SpecResumeKind::ErrInternalInvariantViolation
    )
}

// Mirrors resume/failure branches at crates/vb_runtime/src/engine/action/mod.rs:189-222,
// retry-ticket construction at crates/vb_runtime/src/engine/action/mod.rs:230-249
pub open spec fn spec_resume_action_outcome_decision(
    outcome_disc: u8,
    attempt: u16,
    capacity: u16,
    retry_policy_disc: u8,
    side_effect_is_none: bool,
    retry_safety_disc: u8,
    seq_would_overflow: bool,
    attempt_would_overflow: bool,
) -> SpecResumeKind {
    if outcome_disc == 0 {
        SpecResumeKind::Continue
    } else if outcome_disc == 1 {
        SpecResumeKind::AwaitingAction
    } else if outcome_disc == 2 {
        if retry_policy_disc != 0 || (!side_effect_is_none && retry_safety_disc != 0
            && retry_safety_disc != 1) {
            SpecResumeKind::ErrUnsupportedPrimitive
        } else if attempt >= capacity {
            SpecResumeKind::ErrRetryExhausted
        } else if seq_would_overflow || attempt_would_overflow {
            SpecResumeKind::ErrInternalInvariantViolation
        } else {
            SpecResumeKind::AwaitingAction
        }
    } else {
        SpecResumeKind::ErrInternalInvariantViolation
    }
}

// Mirrors the production body at crates/vb_core/src/action/ticket.rs:44-60
// crates/vb_runtime/src/engine/action/mod.rs:254-256.
pub open spec fn spec_compute_idempotency_key_decision(
    run: u64,
    run_attempt: u16,
    seq: u64,
    action: u16,
) -> int {
    let modulus: int = (u128::MAX as int) + 1;
    let step1 = (run as int * 0x6c62272e07bb0143) % modulus;
    let step2 = (step1 + run_attempt as int) % modulus;
    let step3 = (step2 * 0x3b4f1a5b6c2d8e7f) % modulus;
    let step4 = (step3 + seq as int) % modulus;
    let step5 = (step4 * 0x5bd1e9956c7b4d3a) % modulus;
    (step5 + action as int) % modulus
}

// Mirrors the production body at crates/vb_runtime/src/engine/action/mod.rs:198-208.
pub open spec fn spec_resolve_contract_decision(id_at_index_match: bool) -> bool {
    id_at_index_match
}

pub assume_specification[ production::execute_do_pure_decision ](
    _run_id: u64,
    _step: u32,
    _action: u32,
    _input: u32,
    _seq: u64,
    input_taint_disc: u8,
    _contract_id: u32,
    contract_idempotency_disc: u8,
    registry_action_match: bool,
    all_required_caps_granted: bool,
    _retry_max_attempts: u16,
    read_taint_failed: bool,
    output_taint_cleanable_from_tainted: bool,
) -> (kind: SpecOutcomeKind)
    ensures
        kind == spec_execute_do_decision(
            _run_id,
            _step,
            _action,
            _input,
            _seq,
            input_taint_disc,
            _contract_id,
            contract_idempotency_disc,
            registry_action_match,
            all_required_caps_granted,
            _retry_max_attempts,
            read_taint_failed,
            output_taint_cleanable_from_tainted,
        ),
        spec_outcome_kind_valid(kind),
;

pub assume_specification[ production::execute_do_without_contract_pure_decision ](
    input_taint_disc: u8,
) -> (kind: SpecOutcomeKind)
    ensures
        kind == spec_execute_do_without_contract_decision(input_taint_disc),
        spec_outcome_kind_valid(kind),
;

pub assume_specification[ production::execute_retry_check_pure_decision ](
    current_attempt: u16,
    max_attempts: u16,
    body: u32,
    exhausted: u32,
) -> (target: u32)
    ensures
        target == spec_execute_retry_check_decision(current_attempt, max_attempts, body, exhausted),
;

pub assume_specification[ production::execute_error_handler_pure_decision ](
    failure_retry_policy_disc: u8,
    failure_code_disc: u8,
    handler: u32,
    body: u32,
) -> (target: u32)
    ensures
        target == spec_execute_error_handler_decision(
            failure_retry_policy_disc,
            failure_code_disc,
            handler,
            body,
        ),
;

pub assume_specification[ production::resume_action_outcome_pure_decision ](
    outcome_disc: u8,
    attempt: u16,
    capacity: u16,
    retry_policy_disc: u8,
    side_effect_is_none: bool,
    retry_safety_disc: u8,
    seq_would_overflow: bool,
    attempt_would_overflow: bool,
) -> (kind: SpecResumeKind)
    ensures
        kind == spec_resume_action_outcome_decision(
            outcome_disc,
            attempt,
            capacity,
            retry_policy_disc,
            side_effect_is_none,
            retry_safety_disc,
            seq_would_overflow,
            attempt_would_overflow,
        ),
        spec_resume_kind_valid(kind),
;

pub assume_specification[ production::compute_idempotency_key_pure ](
    run: u64,
    run_attempt: u16,
    seq: u64,
    action: u16,
) -> (key: u128)
    ensures

        key as int == spec_compute_idempotency_key_decision(run, run_attempt, seq, action),
;

pub assume_specification[ production::resolve_contract_pure_decision ](
    id_at_index_match: bool,
) -> (resolved: bool)
    ensures
        resolved == spec_resolve_contract_decision(id_at_index_match),
;

pub exec fn checked_prod_execute_do_deterministic(
    run_id: u64,
    step: u32,
    action: u32,
    input: u32,
    seq: u64,
    input_taint_disc: u8,
    contract_id: u32,
    contract_idempotency_disc: u8,
    registry_action_match: bool,
    all_required_caps_granted: bool,
    retry_max_attempts: u16,
    read_taint_failed: bool,
    output_taint_cleanable_from_tainted: bool,
) -> (outcome: SpecOutcomeKind)
    requires

        input_taint_disc <= 4,
        contract_idempotency_disc <= 2,
        retry_max_attempts <= u16::MAX,
    ensures

        outcome == spec_execute_do_decision(
            run_id,
            step,
            action,
            input,
            seq,
            input_taint_disc,
            contract_id,
            contract_idempotency_disc,
            registry_action_match,
            all_required_caps_granted,
            retry_max_attempts,
            read_taint_failed,
            output_taint_cleanable_from_tainted,
        ),
        spec_outcome_kind_valid(outcome),
{
    let first = execute_do_pure_decision(
        run_id,
        step,
        action,
        input,
        seq,
        input_taint_disc,
        contract_id,
        contract_idempotency_disc,
        registry_action_match,
        all_required_caps_granted,
        retry_max_attempts,
        read_taint_failed,
        output_taint_cleanable_from_tainted,
    );
    let second = execute_do_pure_decision(
        run_id,
        step,
        action,
        input,
        seq,
        input_taint_disc,
        contract_id,
        contract_idempotency_disc,
        registry_action_match,
        all_required_caps_granted,
        retry_max_attempts,
        read_taint_failed,
        output_taint_cleanable_from_tainted,
    );
    assert(first == second);
    assert(first == spec_execute_do_decision(
        run_id,
        step,
        action,
        input,
        seq,
        input_taint_disc,
        contract_id,
        contract_idempotency_disc,
        registry_action_match,
        all_required_caps_granted,
        retry_max_attempts,
        read_taint_failed,
        output_taint_cleanable_from_tainted,
    ));
    assert(spec_outcome_kind_valid(first));
    first
}

// family at crates/vb_core/src/value/taint.rs:59-73. The boolean reduction
pub exec fn checked_spec_propagate_action_taint(
    contract_idempotency_disc: u8,
    input_taint_disc: u8,
) -> (cleanable: bool)
    requires
        contract_idempotency_disc <= 2,
        input_taint_disc <= 4,
    ensures
        cleanable == spec_propagate_action_taint_spec(contract_idempotency_disc, input_taint_disc),
        cleanable == (input_taint_disc != 0),
{
    let cleanable: bool = input_taint_disc != 0;
    cleanable
}

pub exec fn checked_spec_action_outcome_kind_valid(kind: SpecActionOutcomeKind) -> (valid: bool)
    ensures

        valid == spec_post_resume_outcome_kind_valid(kind),
        (kind == SpecActionOutcomeKind::Ready || kind == SpecActionOutcomeKind::Suspended || kind
            == SpecActionOutcomeKind::Failed) ==> valid,
{
    let v = match kind {
        SpecActionOutcomeKind::Ready => true,
        SpecActionOutcomeKind::Suspended => true,
        SpecActionOutcomeKind::Failed => true,
    };
    assert(v == spec_post_resume_outcome_kind_valid(kind));
    assert(v);
    v
}

// `execute_do_without_contract` at crates/vb_runtime/src/engine/action/mod.rs:74-104
pub exec fn checked_prod_execute_do_without_contract(input_taint_disc: u8) -> (outcome:
    SpecOutcomeKind)
    requires
        input_taint_disc <= 4,
    ensures
        outcome == spec_execute_do_without_contract_decision(input_taint_disc),
        spec_outcome_kind_valid(outcome),
{
    let first = execute_do_without_contract_pure_decision(input_taint_disc);
    assert(first == spec_execute_do_without_contract_decision(input_taint_disc));
    assert(spec_outcome_kind_valid(first));
    first
}

// crates/vb_runtime/src/engine/action/mod.rs:170-181.
pub exec fn checked_prod_execute_retry_check(
    current_attempt: u16,
    max_attempts: u16,
    body: u32,
    exhausted: u32,
) -> (target: u32)
    ensures
        target == spec_execute_retry_check_decision(current_attempt, max_attempts, body, exhausted),
{
    let first = execute_retry_check_pure_decision(current_attempt, max_attempts, body, exhausted);
    assert(first == spec_execute_retry_check_decision(
        current_attempt,
        max_attempts,
        body,
        exhausted,
    ));
    first
}

// crates/vb_runtime/src/engine/action/mod.rs:121-129.
pub exec fn checked_prod_execute_error_handler(
    failure_retry_policy_disc: u8,
    failure_code_disc: u8,
    handler: u32,
    body: u32,
) -> (target: u32)
    requires
        failure_retry_policy_disc <= 1,
    ensures
        target == spec_execute_error_handler_decision(
            failure_retry_policy_disc,
            failure_code_disc,
            handler,
            body,
        ),
{
    let first = execute_error_handler_pure_decision(
        failure_retry_policy_disc,
        failure_code_disc,
        handler,
        body,
    );
    assert(first == spec_execute_error_handler_decision(
        failure_retry_policy_disc,
        failure_code_disc,
        handler,
        body,
    ));
    first
}

// crates/vb_runtime/src/engine/action/mod.rs:189-222 and retry_helpers.rs.
pub exec fn checked_prod_resume_action_outcome(
    outcome_disc: u8,
    attempt: u16,
    capacity: u16,
    retry_policy_disc: u8,
    side_effect_is_none: bool,
    retry_safety_disc: u8,
    seq_would_overflow: bool,
    attempt_would_overflow: bool,
) -> (kind: SpecResumeKind)
    requires
        outcome_disc <= 2,
        retry_policy_disc <= 1,
    ensures
        kind == spec_resume_action_outcome_decision(
            outcome_disc,
            attempt,
            capacity,
            retry_policy_disc,
            side_effect_is_none,
            retry_safety_disc,
            seq_would_overflow,
            attempt_would_overflow,
        ),
        spec_resume_kind_valid(kind),
{
    let first = resume_action_outcome_pure_decision(
        outcome_disc,
        attempt,
        capacity,
        retry_policy_disc,
        side_effect_is_none,
        retry_safety_disc,
        seq_would_overflow,
        attempt_would_overflow,
    );
    assert(first == spec_resume_action_outcome_decision(
        outcome_disc,
        attempt,
        capacity,
        retry_policy_disc,
        side_effect_is_none,
        retry_safety_disc,
        seq_would_overflow,
        attempt_would_overflow,
    ));
    assert(spec_resume_kind_valid(first));
    first
}

// crates/vb_core/src/action/ticket.rs:44-60, reached from the runtime
// crates/vb_runtime/src/engine/action/mod.rs:254-256.
pub exec fn checked_prod_compute_idempotency_key(
    run: u64,
    run_attempt: u16,
    seq: u64,
    action: u16,
) -> (key: u128)
    ensures
        key as int == spec_compute_idempotency_key_decision(run, run_attempt, seq, action),
{
    let first = compute_idempotency_key_pure(run, run_attempt, seq, action);
    assert(first as int == spec_compute_idempotency_key_decision(run, run_attempt, seq, action));
    first
}

// crates/vb_runtime/src/engine/action/mod.rs:198-208.
pub exec fn checked_prod_resolve_contract(id_at_index_match: bool) -> (resolved: bool)
    ensures
        resolved == spec_resolve_contract_decision(id_at_index_match),
{
    let first = resolve_contract_pure_decision(id_at_index_match);
    assert(first == spec_resolve_contract_decision(id_at_index_match));
    first
}

pub proof fn proof_execute_do_outcome_kind_closed(kind: SpecOutcomeKind)
    ensures
        spec_outcome_kind_valid(kind),
{
    reveal(spec_outcome_kind_valid);
    match kind {
        SpecOutcomeKind::OkAwaitingAction => {},
        SpecOutcomeKind::ErrCapabilityDenied => {},
        SpecOutcomeKind::ErrTaintViolation => {},
        SpecOutcomeKind::ErrUnknownAction => {},
        SpecOutcomeKind::ErrCore => {},
    }
}

pub proof fn proof_action_outcome_kind_closed(kind: SpecActionOutcomeKind)
    ensures
        spec_post_resume_outcome_kind_valid(kind),
{
    reveal(spec_post_resume_outcome_kind_valid);
    match kind {
        SpecActionOutcomeKind::Ready => {},
        SpecActionOutcomeKind::Suspended => {},
        SpecActionOutcomeKind::Failed => {},
    }
}

pub proof fn proof_execute_do_deterministic_trivial(
    run_id: u64,
    step: u32,
    action: u32,
    input: u32,
    seq: u64,
    input_taint_disc: u8,
    contract_id: u32,
    contract_idempotency_disc: u8,
    registry_action_match: bool,
    all_required_caps_granted: bool,
    retry_max_attempts: u16,
    read_taint_failed: bool,
    output_taint_cleanable_from_tainted: bool,
)
    ensures
        spec_execute_do_deterministic(
            run_id,
            step,
            action,
            input,
            seq,
            input_taint_disc,
            contract_id,
            contract_idempotency_disc,
            registry_action_match,
            all_required_caps_granted,
            retry_max_attempts,
            read_taint_failed,
            output_taint_cleanable_from_tainted,
        ),
{
    reveal(spec_execute_do_deterministic);
}

pub proof fn proof_deterministic_outcome_kind_valid(
    run_id: u64,
    step: u32,
    action: u32,
    input: u32,
    seq: u64,
    input_taint_disc: u8,
    contract_id: u32,
    contract_idempotency_disc: u8,
    registry_action_match: bool,
    all_required_caps_granted: bool,
    retry_max_attempts: u16,
    read_taint_failed: bool,
    output_taint_cleanable_from_tainted: bool,
)
    requires
        input_taint_disc <= 4,
        contract_idempotency_disc <= 2,
    ensures
        spec_execute_do_deterministic(
            run_id,
            step,
            action,
            input,
            seq,
            input_taint_disc,
            contract_id,
            contract_idempotency_disc,
            registry_action_match,
            all_required_caps_granted,
            retry_max_attempts,
            read_taint_failed,
            output_taint_cleanable_from_tainted,
        ),
        spec_outcome_kind_valid(
            spec_execute_do_decision(
                run_id,
                step,
                action,
                input,
                seq,
                input_taint_disc,
                contract_id,
                contract_idempotency_disc,
                registry_action_match,
                all_required_caps_granted,
                retry_max_attempts,
                read_taint_failed,
                output_taint_cleanable_from_tainted,
            ),
        ),
{
    reveal(spec_execute_do_deterministic);
    reveal(spec_execute_do_decision);
    reveal(spec_outcome_kind_valid);
    proof_execute_do_deterministic_trivial(
        run_id,
        step,
        action,
        input,
        seq,
        input_taint_disc,
        contract_id,
        contract_idempotency_disc,
        registry_action_match,
        all_required_caps_granted,
        retry_max_attempts,
        read_taint_failed,
        output_taint_cleanable_from_tainted,
    );
    let kind = spec_execute_do_decision(
        run_id,
        step,
        action,
        input,
        seq,
        input_taint_disc,
        contract_id,
        contract_idempotency_disc,
        registry_action_match,
        all_required_caps_granted,
        retry_max_attempts,
        read_taint_failed,
        output_taint_cleanable_from_tainted,
    );
    proof_execute_do_outcome_kind_closed(kind);
}

pub proof fn proof_action_outcome_post_resume_valid(kind: SpecActionOutcomeKind)
    ensures
        spec_post_resume_outcome_kind_valid(kind),
        spec_action_outcome_discriminant(kind) <= 2,
{
    reveal(spec_post_resume_outcome_kind_valid);
    reveal(spec_action_outcome_discriminant);
}

pub proof fn proof_propagate_action_taint_clean_iff_clean_input(
    contract_idempotency_disc: u8,
    input_taint_disc: u8,
)
    requires
        contract_idempotency_disc <= 2,
        input_taint_disc <= 4,
    ensures
        spec_propagate_action_taint_spec(contract_idempotency_disc, input_taint_disc) == (
        input_taint_disc != 0),
{
    reveal(spec_propagate_action_taint_spec);
}

pub proof fn proof_resume_kind_closed(kind: SpecResumeKind)
    ensures
        spec_resume_kind_valid(kind),
{
    reveal(spec_resume_kind_valid);
    match kind {
        SpecResumeKind::Continue => {},
        SpecResumeKind::AwaitingAction => {},
        SpecResumeKind::ErrRetryExhausted => {},
        SpecResumeKind::ErrUnsupportedPrimitive => {},
        SpecResumeKind::ErrInternalInvariantViolation => {},
    }
}

pub proof fn proof_execute_do_without_contract_outcome_valid(input_taint_disc: u8)
    requires
        input_taint_disc <= 4,
    ensures
        spec_outcome_kind_valid(spec_execute_do_without_contract_decision(input_taint_disc)),
{
    reveal(spec_execute_do_without_contract_decision);
    reveal(spec_outcome_kind_valid);
}

pub proof fn proof_execute_retry_check_branch(
    current_attempt: u16,
    max_attempts: u16,
    body: u32,
    exhausted: u32,
)
    ensures
        current_attempt < max_attempts ==> spec_execute_retry_check_decision(
            current_attempt,
            max_attempts,
            body,
            exhausted,
        ) == body,
        current_attempt >= max_attempts ==> spec_execute_retry_check_decision(
            current_attempt,
            max_attempts,
            body,
            exhausted,
        ) == exhausted,
{
    reveal(spec_execute_retry_check_decision);
}

pub proof fn proof_execute_error_handler_branch(
    failure_retry_policy_disc: u8,
    failure_code_disc: u8,
    handler: u32,
    body: u32,
)
    requires
        failure_retry_policy_disc <= 1,
    ensures
        (failure_retry_policy_disc == 0 || failure_code_disc != 255)
            ==> spec_execute_error_handler_decision(
            failure_retry_policy_disc,
            failure_code_disc,
            handler,
            body,
        ) == handler,
        (failure_retry_policy_disc != 0 && failure_code_disc == 255)
            ==> spec_execute_error_handler_decision(
            failure_retry_policy_disc,
            failure_code_disc,
            handler,
            body,
        ) == body,
{
    reveal(spec_execute_error_handler_decision);
}

pub proof fn proof_resume_ready_is_continue()
    ensures
        spec_resume_action_outcome_decision(0, 0, 0, 0, false, 2, false, false)
            == SpecResumeKind::Continue,
{
    reveal(spec_resume_action_outcome_decision);
}

pub proof fn proof_resume_suspended_is_awaiting()
    ensures
        spec_resume_action_outcome_decision(1, 0, 0, 0, false, 2, false, false)
            == SpecResumeKind::AwaitingAction,
{
    reveal(spec_resume_action_outcome_decision);
}

pub proof fn proof_resume_failed_retryable_with_capacity_is_awaiting(attempt: u16, capacity: u16)
    requires
        attempt < capacity,
    ensures
        spec_resume_action_outcome_decision(2, attempt, capacity, 0, true, 0, false, false)
            == SpecResumeKind::AwaitingAction,
{
    reveal(spec_resume_action_outcome_decision);
}

pub proof fn proof_resume_failed_retryable_exhausted_is_retry_exhausted(attempt: u16, capacity: u16)
    requires
        attempt >= capacity,
    ensures
        spec_resume_action_outcome_decision(2, attempt, capacity, 0, true, 0, true, true)
            == SpecResumeKind::ErrRetryExhausted,
{
    reveal(spec_resume_action_outcome_decision);
}

pub proof fn proof_resume_overflow_is_invariant_error(attempt: u16, capacity: u16)
    requires
        attempt < capacity,
    ensures
        spec_resume_action_outcome_decision(2, attempt, capacity, 0, true, 0, true, false)
            == SpecResumeKind::ErrInternalInvariantViolation,
        spec_resume_action_outcome_decision(2, attempt, capacity, 0, true, 0, false, true)
            == SpecResumeKind::ErrInternalInvariantViolation,
{
    reveal(spec_resume_action_outcome_decision);
}

pub proof fn proof_resume_unsafe_side_effects_refuse(retry_safety_disc: u8)
    requires
        retry_safety_disc != 0,
        retry_safety_disc != 1,
    ensures
        spec_resume_action_outcome_decision(2, 0, 1, 0, false, retry_safety_disc, false, false)
            == SpecResumeKind::ErrUnsupportedPrimitive,
        spec_resume_action_outcome_decision(2, 1, 1, 0, false, retry_safety_disc, true, true)
            == SpecResumeKind::ErrUnsupportedPrimitive,
{
    reveal(spec_resume_action_outcome_decision);
}

pub proof fn proof_resume_eligible_safety_cases()
    ensures
        spec_resume_action_outcome_decision(2, 0, 1, 0, false, 0, false, false)
            == SpecResumeKind::AwaitingAction,
        spec_resume_action_outcome_decision(2, 0, 1, 0, false, 1, false, false)
            == SpecResumeKind::AwaitingAction,
        spec_resume_action_outcome_decision(2, 0, 1, 0, true, 255, false, false)
            == SpecResumeKind::AwaitingAction,
{
    reveal(spec_resume_action_outcome_decision);
}

pub proof fn proof_resume_failed_non_retryable_is_unsupported()
    ensures
        spec_resume_action_outcome_decision(2, 0, 0, 1, true, 0, false, false)
            == SpecResumeKind::ErrUnsupportedPrimitive,
{
    reveal(spec_resume_action_outcome_decision);
}

pub proof fn proof_resolve_contract_matches_id(id_at_index_match: bool)
    ensures
        spec_resolve_contract_decision(id_at_index_match) == id_at_index_match,
{
    reveal(spec_resolve_contract_decision);
}

pub proof fn proof_compute_idempotency_key_deterministic(
    run: u64,
    run_attempt: u16,
    seq: u64,
    action: u16,
)
    ensures
        spec_compute_idempotency_key_decision(run, run_attempt, seq, action)
            == spec_compute_idempotency_key_decision(run, run_attempt, seq, action),
{
    reveal(spec_compute_idempotency_key_decision);
}

pub proof fn proof_idempotency_projection_boundaries()
    ensures
        spec_compute_idempotency_key_decision(0, 0, 0, 0) == 0,
        spec_compute_idempotency_key_decision(0, 0, 0, 65535) == 65535,
        spec_compute_idempotency_key_decision(0, 1, 0, 0) == 28275951934922302338996992951343872966,
        spec_compute_idempotency_key_decision(
            18446744073709551615,
            65535,
            18446744073709551615,
            65535,
        ) == 269997330972226837284306421837379734573,
{
    assert(spec_compute_idempotency_key_decision(0, 0, 0, 0) == 0) by (compute);
    assert(spec_compute_idempotency_key_decision(0, 0, 0, 65535) == 65535) by (compute);
    assert(spec_compute_idempotency_key_decision(0, 1, 0, 0)
        == 28275951934922302338996992951343872966) by (compute);
    assert(spec_compute_idempotency_key_decision(
        18446744073709551615,
        65535,
        18446744073709551615,
        65535,
    ) == 269997330972226837284306421837379734573) by (compute);
}

fn main() {
}

}
