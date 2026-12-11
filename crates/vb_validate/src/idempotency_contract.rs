#![forbid(unsafe_code)]

//! Verifier-side idempotency contract checks for typed workflow IR.

use vb_core::action::{ActionContract, Idempotency, RetrySafety, SideEffect};
use vb_core::ids::ActionId;
use vb_core::workflow::{CompiledNodeKind, WorkflowParts};

mod completeness;
mod errors;
use completeness::ensure_contract_completeness;
pub use errors::{
    IdempotencyContractError, IdempotencyContractErrors, IdempotencyContractResult,
    IdempotencyContractViolation,
};

/// Validates workflow-specific contract completeness, then idempotency legality.
pub fn validate_workflow_idempotency_contracts(
    parts: &WorkflowParts,
    action_contracts: &[ActionContract],
) -> IdempotencyContractResult<()> {
    ensure_contract_completeness(parts, action_contracts)?;
    collect_workflow_idempotency_violations(parts, action_contracts)
        .map_err(IdempotencyContractError::IdempotencyViolations)
}
/// Validates one action contract against the static idempotency decision table.
pub fn validate_action_idempotency_contract(
    contract: &ActionContract,
) -> Result<(), IdempotencyContractViolation> {
    is_statically_idempotent_contract(contract)
}

/// Collects all idempotency violations in input contract traversal order.
pub fn collect_idempotency_contract_violations(
    action_contracts: &[ActionContract],
) -> Result<(), IdempotencyContractErrors> {
    errors_from_violations(
        action_contracts
            .iter()
            .filter_map(|contract| is_statically_idempotent_contract(contract).err()),
    )
}
/// Returns whether a single action contract is statically idempotent.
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
        // `SideEffect`, `RetrySafety`, and `Idempotency` are all `#[non_exhaustive]`.
        // Any unrecognized combination is treated as an invalid contract.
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
fn collect_workflow_idempotency_violations(
    parts: &WorkflowParts,
    action_contracts: &[ActionContract],
) -> Result<(), IdempotencyContractErrors> {
    errors_from_violations(
        parts
            .nodes
            .iter()
            .filter_map(|node| do_action(&node.kind))
            .flat_map(|action_id| {
                action_contracts
                    .iter()
                    .filter(move |contract| contract.id == action_id)
                    .filter_map(|contract| is_statically_idempotent_contract(contract).err())
            }),
    )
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

fn do_action(kind: &CompiledNodeKind) -> Option<ActionId> {
    match kind {
        CompiledNodeKind::Do { action, .. } => Some(*action),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::make_parts;
    use vb_core::action::{ActionName, ActionNameError};
    use vb_core::ids::{SlotIdx, StepIdx};
    use vb_core::workflow::node;

    fn test_contract(
        id: ActionId,
        side_effect: SideEffect,
        idempotency: Idempotency,
        retry_safety: RetrySafety,
    ) -> Result<ActionContract, ActionNameError> {
        Ok(ActionContract {
            id,
            name: ActionName::new("test-action")?,
            input_slot_count: 1,
            output_slot_count: 1,
            max_input_bytes: 1_024,
            max_output_bytes: 1_024,
            timeout_ms: 1_000,
            idempotency,
            side_effect,
            retry_safety,
            required_capabilities: Box::new([]),
        })
    }
    #[test]
    fn duplicate_action_contract_cannot_shadow_invalid_idempotency_contract()
    -> Result<(), ActionNameError> {
        let action_id = ActionId::new(7);
        let do_node = node(
            StepIdx::new(0),
            CompiledNodeKind::Do {
                action: action_id,
                input: SlotIdx::new(0),
            },
            None,
            None,
        );
        let parts = make_parts(vec![do_node], 1);
        let contracts = [
            test_contract(
                action_id,
                SideEffect::None,
                Idempotency::DeterministicPure,
                RetrySafety::Safe,
            )?,
            test_contract(
                action_id,
                SideEffect::Writes,
                Idempotency::IdempotentExternal,
                RetrySafety::Unsafe,
            )?,
        ];

        let result = validate_workflow_idempotency_contracts(&parts, &contracts);

        assert_eq!(
            result,
            Err(IdempotencyContractError::IdempotencyViolations(
                IdempotencyContractErrors(Box::from([
                    IdempotencyContractViolation::SideEffectingRetryUnsafe {
                        action: action_id,
                        side_effect: SideEffect::Writes,
                        idempotency: Idempotency::IdempotentExternal,
                        retry_safety: RetrySafety::Unsafe,
                    }
                ]))
            ))
        );
        Ok(())
    }
}
