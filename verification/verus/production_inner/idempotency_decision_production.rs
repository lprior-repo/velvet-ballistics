//   - `vb_core::action::SideEffect`         (crates/vb_core/src/action/contract.rs:18-24)
// Production `crates/vb_core/src/action/contract.rs:18-24`
//   - `vb_core::action::RetrySafety`        (crates/vb_core/src/action/contract.rs:29-33)
// Production `crates/vb_core/src/action/contract.rs:29-33`
//   - `vb_core::action::Idempotency`        (crates/vb_core/src/action/contract.rs:9-13)
// Production `crates/vb_core/src/action/contract.rs:9-13`
//   - `vb_core::action::ActionContract`     (crates/vb_core/src/action/contract.rs:59-70)
//                                            (crates/vb_storage/src/admission.rs:123-135)
// Production `crates/vb_storage/src/admission.rs:123-135`
//                                            (crates/vb_validate/src/idempotency_contract.rs:38-83)
// Production `crates/vb_validate/src/idempotency_contract.rs:38-83`
// DRIFT POLICY: `crates/vb_core/src/action/contract.rs:9-70`
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

#[derive(Clone, Copy)]
pub enum SideEffect {
    None,
    Writes,
    Sends,
    Creates,
    Destroys,
}

#[derive(Clone, Copy)]
pub enum RetrySafety {
    Safe,
    KeyRequired,
    Unsafe,
}

#[derive(Clone, Copy)]
pub enum Idempotency {
    DeterministicPure,
    IdempotentExternal,
    AtLeastOnceExternal,
}

#[derive(Clone, Copy)]
pub struct ActionId(pub u16);

#[derive(Clone, Copy)]
pub struct ActionContract {
    pub id: ActionId,
    pub side_effect: SideEffect,
    pub retry_safety: RetrySafety,
    pub idempotency: Idempotency,
}

#[derive(Clone, Copy)]
pub enum IdempotencyContractViolation {
    SideEffectingRetryUnsafe {
        action: ActionId,
        side_effect: SideEffect,
        idempotency: Idempotency,
        retry_safety: RetrySafety,
    },
    SideEffectingAtLeastOnceExternal {
        action: ActionId,
        side_effect: SideEffect,
        idempotency: Idempotency,
        retry_safety: RetrySafety,
    },
    SideEffectingDeterministicPure {
        action: ActionId,
        side_effect: SideEffect,
        idempotency: Idempotency,
        retry_safety: RetrySafety,
    },
    InvalidContract {
        action: ActionId,
        side_effect: SideEffect,
        idempotency: Idempotency,
        retry_safety: RetrySafety,
    },
}

#[verifier::external]
pub fn is_contract_idempotency_accepted(contract: &ActionContract) -> bool {
    match (
        contract.side_effect,
        contract.retry_safety,
        contract.idempotency,
    ) {
        (SideEffect::None, _, _) => true,
        (_, RetrySafety::Unsafe, _) => false,
        (_, _, Idempotency::AtLeastOnceExternal | Idempotency::DeterministicPure) => false,
        (_, RetrySafety::Safe | RetrySafety::KeyRequired, Idempotency::IdempotentExternal) => true,
        _ => false,
    }
}

#[verifier::external]
pub fn is_statically_idempotent_contract(
    contract: &ActionContract,
) -> Result<(), IdempotencyContractViolation> {
    match (
        contract.side_effect,
        contract.retry_safety,
        contract.idempotency,
    ) {
        (SideEffect::None, _, _) => Ok(()),
        (side_effect, RetrySafety::Unsafe, idempotency) => {
            Err(IdempotencyContractViolation::SideEffectingRetryUnsafe {
                action: contract.id,
                side_effect,
                idempotency,
                retry_safety: RetrySafety::Unsafe,
            })
        }
        (side_effect, retry_safety, Idempotency::AtLeastOnceExternal) => Err(
            IdempotencyContractViolation::SideEffectingAtLeastOnceExternal {
                action: contract.id,
                side_effect,
                idempotency: Idempotency::AtLeastOnceExternal,
                retry_safety,
            },
        ),
        (side_effect, retry_safety, Idempotency::DeterministicPure) => Err(
            IdempotencyContractViolation::SideEffectingDeterministicPure {
                action: contract.id,
                side_effect,
                idempotency: Idempotency::DeterministicPure,
                retry_safety,
            },
        ),
        (_, RetrySafety::Safe | RetrySafety::KeyRequired, Idempotency::IdempotentExternal) => {
            Ok(())
        }
        (side_effect, retry_safety, idempotency) => {
            Err(IdempotencyContractViolation::InvalidContract {
                action: contract.id,
                side_effect,
                retry_safety,
                idempotency,
            })
        }
    }
}
