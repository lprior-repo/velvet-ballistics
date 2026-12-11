//! Cold-path validation for the dense registry used by numeric action dispatch.
use super::{ActionContract, ActionNameError};
use crate::ActionId;

/// A contract registry cannot be used by the production numeric dispatcher.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ActionRegistryError {
    /// An entry cannot be represented by the action identifier domain.
    #[error("action registry index {index} exceeds the identifier range")]
    IndexOverflow { index: usize },
    /// Sparse, reordered, or duplicate identifiers violate direct dispatch.
    #[error("action registry index {index} has ID {actual:?}, expected {expected:?}")]
    IndexMismatch {
        index: usize,
        expected: ActionId,
        actual: ActionId,
    },
    /// Deserialized names must satisfy the same rules as constructor input.
    #[error("action {action:?} has an invalid name: {source}")]
    InvalidName {
        action: ActionId,
        #[source]
        source: ActionNameError,
    },
}

/// Validate the exact dense registry consumed by indexed runtime dispatch.
/// Requiring index == identifier also excludes duplicate identifiers.
pub fn validate_action_registry(contracts: &[ActionContract]) -> Result<(), ActionRegistryError> {
    for (index, contract) in contracts.iter().enumerate() {
        let expected = ActionId::new(
            u16::try_from(index).map_err(|_| ActionRegistryError::IndexOverflow { index })?,
        );
        if contract.id != expected {
            return Err(ActionRegistryError::IndexMismatch {
                index,
                expected,
                actual: contract.id,
            });
        }
        contract
            .name
            .validate_stored()
            .map_err(|source| ActionRegistryError::InvalidName {
                action: contract.id,
                source,
            })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{ActionRegistryError, validate_action_registry};
    use crate::ActionId;
    use crate::action::{
        ActionContract, ActionName, ActionNameError, Idempotency, RetrySafety, SideEffect,
    };

    fn contract_with_name(id: ActionId, name: ActionName) -> ActionContract {
        ActionContract {
            id,
            name,
            input_slot_count: 1,
            output_slot_count: 1,
            max_input_bytes: 1024,
            max_output_bytes: 1024,
            timeout_ms: 5000,
            idempotency: Idempotency::DeterministicPure,
            side_effect: SideEffect::None,
            retry_safety: RetrySafety::Safe,
            required_capabilities: Box::new([]),
        }
    }

    #[test]
    fn registry_rejects_deserialized_untrimmed_action_name() {
        let contract = contract_with_name(
            ActionId::new(0),
            ActionName::from_static_infallible("  send-email  "),
        );
        assert_eq!(
            validate_action_registry(&[contract]),
            Err(ActionRegistryError::InvalidName {
                action: ActionId::new(0),
                source: ActionNameError::ContainsWhitespace,
            })
        );
    }

    #[test]
    fn registry_accepts_canonical_trimmed_action_name() -> Result<(), Box<dyn std::error::Error>> {
        let name = ActionName::new("  send-email  ")?;
        let contract = contract_with_name(ActionId::new(0), name);
        validate_action_registry(&[contract])?;
        Ok(())
    }
}
