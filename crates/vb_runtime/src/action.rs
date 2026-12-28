#![forbid(unsafe_code)]

pub(crate) mod dispatch_guard;
use std::collections::HashMap;

use vb_core::action::{
    ActionContract, ActionError, ActionInput, ActionName, ActionOutcome, ActionResult, ActionTicket,
};
use vb_core::ids::ActionId;

pub use crate::idempotency::IdempotencyTracker;

const MAX_REGISTERED_ACTIONS: usize = 65_535;

#[derive(Debug, Clone)]
pub struct ActionRegistry {
    slots: Vec<ActionSlot>,
    by_name: HashMap<ActionName, ActionId>,
    registered_count: usize,
}

#[derive(Debug, Clone)]
enum ActionSlot {
    Empty,
    Registered(ActionContract),
}

impl ActionRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self {
            slots: Vec::new(),
            by_name: HashMap::new(),
            registered_count: 0,
        }
    }

    pub fn register(&mut self, contract: ActionContract) -> ActionResult<()> {
        let index = contract.id.get();
        let slot = usize::from(index);
        if slot >= MAX_REGISTERED_ACTIONS {
            return Err(ActionError::UnknownAction {
                action: contract.id,
            });
        }

        if matches!(self.slots.get(slot), Some(ActionSlot::Registered(_))) {
            return Err(ActionError::DispatchFailed);
        }

        if self.by_name.contains_key(&contract.name) {
            return Err(ActionError::UnknownAction {
                action: contract.id,
            });
        }

        let next_count = self
            .registered_count
            .checked_add(1)
            .ok_or(ActionError::DispatchFailed)?;

        self.ensure_slot_capacity(slot)?;

        let contract_name = contract.name.clone();
        let contract_id = contract.id;

        self.write_empty_slot(slot, contract)?;
        self.registered_count = next_count;

        self.by_name.insert(contract_name, contract_id);

        Ok(())
    }

    fn ensure_slot_capacity(&mut self, slot: usize) -> ActionResult<()> {
        let needed = slot.checked_add(1).ok_or(ActionError::DispatchFailed)?;
        if needed > self.slots.len() {
            self.slots.resize_with(needed, || ActionSlot::Empty);
        }
        Ok(())
    }

    fn write_empty_slot(&mut self, slot: usize, contract: ActionContract) -> ActionResult<()> {
        match self.slots.get_mut(slot) {
            Some(empty_slot @ ActionSlot::Empty) => {
                *empty_slot = ActionSlot::Registered(contract);
                Ok(())
            }
            Some(ActionSlot::Registered(_)) => Err(ActionError::DispatchFailed),
            None => Err(ActionError::DispatchFailed),
        }
    }

    pub fn resolve_compile_time(&self, action: ActionId) -> ActionResult<&ActionContract> {
        let index = usize::from(action.get());
        self.slots
            .get(index)
            .and_then(ActionSlot::registered_contract)
            .filter(|contract| dispatch_guard::identity(contract.id.get(), action.get()))
            .ok_or(ActionError::UnknownAction { action })
    }

    pub fn resolve_by_name(&self, name: &ActionName) -> ActionResult<&ActionContract> {
        let action_id = self
            .by_name
            .get(name)
            .ok_or_else(|| ActionError::UnknownAction {
                action: ActionId::new(0),
            })?;
        self.resolve_compile_time(*action_id)
    }

    pub fn dispatch(
        &self,
        input: &ActionInput,
        contract: &ActionContract,
    ) -> ActionResult<ActionOutcome> {
        let resolved = self.resolve_compile_time(input.action)?;
        if !dispatch_guard::identity(resolved.id.get(), contract.id.get()) {
            return Err(ActionError::UnknownAction {
                action: input.action,
            });
        }
        dispatch_generic(input, resolved)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.registered_count
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.registered_count == 0
    }

    #[must_use]
    pub fn registered_contracts(&self) -> Vec<&ActionContract> {
        self.slots
            .iter()
            .filter_map(ActionSlot::registered_contract)
            .collect()
    }
}

impl ActionSlot {
    fn registered_contract(&self) -> Option<&ActionContract> {
        match self {
            Self::Empty => None,
            Self::Registered(contract) => Some(contract),
        }
    }
}

impl Default for ActionRegistry {
    fn default() -> Self {
        Self::new()
    }
}

fn dispatch_generic(input: &ActionInput, contract: &ActionContract) -> ActionResult<ActionOutcome> {
    validate_input_bytes(input, contract)?;
    let ticket = ActionTicket {
        run: input.run,
        step: input.step,
        seq: input.ticket.seq,
        action: input.action,
        run_attempt: input.ticket.run_attempt,
        attempt: input.ticket.attempt,
        idempotency_key: input.ticket.idempotency_key,
        capacity: input.ticket.capacity,
        fencing_token: input.ticket.fencing_token,
    };
    Ok(ActionOutcome::Suspended(ticket))
}

fn validate_input_bytes(input: &ActionInput, contract: &ActionContract) -> ActionResult<()> {
    let actual_bytes = input.encoded_len();
    if !dispatch_guard::input_fits(actual_bytes, contract.max_input_bytes) {
        return Err(ActionError::PayloadTooLarge {
            max_bytes: contract.max_input_bytes,
            actual_bytes,
        });
    }
    Ok(())
}

#[cfg(test)]
#[path = "action/tests.rs"]
mod tests;

#[cfg(test)]
proptest::proptest! {
    #[test]
    fn registry_slot_growth(indices in proptest::collection::vec(0_usize..128, 1..32)) {
        let mut registry = ActionRegistry::new();
        let mut largest = 0;
        for slot in indices {
            largest = largest.max(slot);
            registry.ensure_slot_capacity(slot)?;
            proptest::prop_assert_eq!(registry.slots.len(), largest + 1);
            proptest::prop_assert!(registry.slots.iter().all(|s| matches!(s, ActionSlot::Empty)));
        }
        proptest::prop_assert!(registry.ensure_slot_capacity(usize::MAX).is_err());
        proptest::prop_assert_eq!(registry.slots.len(), largest + 1);
    }
}
