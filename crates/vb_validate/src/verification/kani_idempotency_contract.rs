#![forbid(unsafe_code)]

use crate::idempotency_contract::IdempotencyContractViolation;
use crate::idempotency_contract::is_statically_idempotent_contract as static_check;
use vb_core::action::{ActionContract, ActionName, Idempotency, RetrySafety, SideEffect};
use vb_core::ids::ActionId;

// Choose independently from all five effects, three retry policies and
// three idempotency classes. One symbolic call covers all 45 table entries.
fn effectful() -> SideEffect {
    match kani::any::<u8>() {
        0 => SideEffect::Writes,
        1 => SideEffect::Sends,
        2 => SideEffect::Creates,
        _ => SideEffect::Destroys,
    }
}

fn retryable() -> RetrySafety {
    if kani::any() {
        RetrySafety::Safe
    } else {
        RetrySafety::KeyRequired
    }
}

pub fn contract() -> ActionContract {
    ActionContract {
        id: ActionId::new(kani::any()),
        name: ActionName::from_static_infallible("test-action"),
        input_slot_count: kani::any(),
        output_slot_count: kani::any(),
        max_input_bytes: kani::any(),
        max_output_bytes: kani::any(),
        timeout_ms: kani::any(),
        side_effect: if kani::any() {
            SideEffect::None
        } else {
            effectful()
        },
        retry_safety: if kani::any() {
            RetrySafety::Unsafe
        } else {
            retryable()
        },
        idempotency: match kani::any::<u8>() {
            0 => Idempotency::DeterministicPure,
            1 => Idempotency::IdempotentExternal,
            _ => Idempotency::AtLeastOnceExternal,
        },
        required_capabilities: Box::new([]),
    }
}

#[kani::proof]
fn kani_decision_001_all_combinations() {
    let input = contract();
    let result = static_check(&input);
    let may_retry = input.retry_safety != RetrySafety::Unsafe
        && input.idempotency == Idempotency::IdempotentExternal;
    assert_eq!(
        result.is_ok(),
        input.side_effect == SideEffect::None || may_retry
    );
    assert_eq!(result, static_check(&input));
}

#[kani::proof]
fn decision_table_ok_branch() {
    let mut input = contract();
    input.side_effect = SideEffect::None;
    assert!(static_check(&input).is_ok());

    input.side_effect = effectful();
    input.retry_safety = retryable();
    input.idempotency = Idempotency::IdempotentExternal;
    assert!(static_check(&input).is_ok());
}

#[kani::proof]
// memcmp compares the 24 bytes of this exact reason and checks for exit.
#[kani::unwind(25)]
fn decision_table_unsafe_rejected() {
    let mut input = contract();
    input.side_effect = effectful();
    input.retry_safety = RetrySafety::Unsafe;
    assert_eq!(
        static_check(&input),
        Err(IdempotencyContractViolation::SideEffectingRetryUnsafe {
            action: input.id,
            side_effect: input.side_effect,
            idempotency: input.idempotency,
            retry_safety: input.retry_safety,
        })
    );
    assert!(matches!(static_check(&input), Err(error)
        if error.reason_category() == "IDEMPOTENCY_RETRY_UNSAFE"));
}

#[kani::proof]
// memcmp compares the 34 bytes of this exact reason and checks for exit.
#[kani::unwind(35)]
fn decision_table_at_least_once_rejected() {
    let mut input = contract();
    input.side_effect = effectful();
    input.retry_safety = retryable();
    input.idempotency = Idempotency::AtLeastOnceExternal;
    assert_eq!(
        static_check(&input),
        Err(
            IdempotencyContractViolation::SideEffectingAtLeastOnceExternal {
                action: input.id,
                side_effect: input.side_effect,
                idempotency: input.idempotency,
                retry_safety: input.retry_safety,
            }
        )
    );
    assert!(matches!(static_check(&input), Err(error)
        if error.reason_category() == "IDEMPOTENCY_AT_LEAST_ONCE_EXTERNAL"));
}

#[kani::proof]
// memcmp compares the 45 bytes of this exact reason and checks for exit.
#[kani::unwind(46)]
fn decision_table_deterministic_rejected() {
    let mut input = contract();
    input.side_effect = effectful();
    input.retry_safety = retryable();
    input.idempotency = Idempotency::DeterministicPure;
    assert_eq!(
        static_check(&input),
        Err(
            IdempotencyContractViolation::SideEffectingDeterministicPure {
                action: input.id,
                side_effect: input.side_effect,
                idempotency: input.idempotency,
                retry_safety: input.retry_safety,
            }
        )
    );
    assert!(matches!(static_check(&input), Err(error)
        if error.reason_category() == "IDEMPOTENCY_SIDE_EFFECTING_DETERMINISTIC_PURE"));
}
