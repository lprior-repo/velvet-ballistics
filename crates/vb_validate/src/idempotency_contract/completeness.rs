//! Workflow-to-action-contract completeness checks: missing and orphan contracts.

use super::{IdempotencyContractError, IdempotencyContractResult, do_action};
use vb_core::action::ActionContract;
use vb_core::ids::ActionId;
use vb_core::workflow::WorkflowParts;

pub(super) fn ensure_contract_completeness(
    parts: &WorkflowParts,
    action_contracts: &[ActionContract],
) -> IdempotencyContractResult<()> {
    match first_missing_contract(parts, action_contracts) {
        Some(error) => Err(error),
        None => match first_orphan_contract(parts, action_contracts) {
            Some(error) => Err(error),
            None => Ok(()),
        },
    }
}

fn first_missing_contract(
    parts: &WorkflowParts,
    action_contracts: &[ActionContract],
) -> Option<IdempotencyContractError> {
    parts
        .nodes
        .iter()
        .enumerate()
        .find_map(|(node_index, node)| {
            do_action(&node.kind).and_then(|action_id| {
                has_contract(action_contracts, action_id)
                    .then_some(())
                    .map_or_else(
                        || {
                            Some(IdempotencyContractError::ActionContractMissing {
                                action_id,
                                node_index,
                            })
                        },
                        |_| None,
                    )
            })
        })
}

fn first_orphan_contract(
    parts: &WorkflowParts,
    action_contracts: &[ActionContract],
) -> Option<IdempotencyContractError> {
    action_contracts.iter().find_map(|contract| {
        has_do_action(parts, contract.id).then_some(()).map_or_else(
            || {
                Some(IdempotencyContractError::ActionContractOrphan {
                    action_id: contract.id,
                })
            },
            |_| None,
        )
    })
}

fn has_contract(action_contracts: &[ActionContract], action_id: ActionId) -> bool {
    action_contracts
        .iter()
        .any(|contract| contract.id == action_id)
}

fn has_do_action(parts: &WorkflowParts, action_id: ActionId) -> bool {
    parts
        .nodes
        .iter()
        .filter_map(|node| do_action(&node.kind))
        .any(|do_action_id| do_action_id == action_id)
}
