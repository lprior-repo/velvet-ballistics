#![forbid(unsafe_code)]

use vb_core::action::{ActionContract, Idempotency, RetrySafety, SideEffect};

mod errors;
pub use errors::{
    IdempotencyContractError, IdempotencyContractErrors, IdempotencyContractResult,
    IdempotencyContractViolation,
};

pub fn validate_action_idempotency_contract(
    contract: &ActionContract,
) -> Result<(), IdempotencyContractViolation> {
    is_statically_idempotent_contract(contract)
}

pub fn collect_idempotency_contract_violations(
    action_contracts: &[ActionContract],
) -> Result<(), IdempotencyContractErrors> {
    errors_from_violations(
        action_contracts
            .iter()
            .filter_map(|contract| is_statically_idempotent_contract(contract).err()),
    )
}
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
fn errors_from_violations(
    violations: impl Iterator<Item = IdempotencyContractViolation>,
) -> Result<(), IdempotencyContractErrors> {
    let collected: Box<[_]> = violations.collect();
    if collected.is_empty() {
        Ok(())
    } else {
        Err(IdempotencyContractErrors(collected))
    }
}
