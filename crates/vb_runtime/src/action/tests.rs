use super::*;
use vb_core::action::{ActionName, Idempotency, RetrySafety, SideEffect};
use vb_core::ids::{RunId, SeqNo, SlotIdx, StepIdx};

fn contract_fixture(id: u16) -> ActionContract {
    ActionContract {
        id: ActionId::new(id),
        name: ActionName::new(format!("test-action-{id}")).unwrap(),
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

fn ticket_fixture(action: u16) -> ActionTicket {
    ActionTicket {
        run: RunId::new(1),
        step: StepIdx::new(0),
        seq: SeqNo::new(0),
        action: ActionId::new(action),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 1,
        fencing_token: 0,
    }
}

fn payload_fixture(encoded_len: u32) -> ActionResult<Vec<u8>> {
    let len = usize::try_from(encoded_len).map_err(|_| ActionError::PayloadTooLarge {
        max_bytes: u32::MAX,
        actual_bytes: encoded_len,
    })?;
    Ok(vec![0u8; len])
}

fn input_fixture(action: u16) -> ActionResult<ActionInput> {
    let contract = contract_fixture(action);
    input_fixture_with_contract(action, 1, &contract, ticket_fixture(action))
}

fn input_fixture_with_contract(
    action: u16,
    encoded_len: u32,
    contract: &ActionContract,
    ticket: ActionTicket,
) -> ActionResult<ActionInput> {
    let payload = payload_fixture(encoded_len)?;
    ActionInput::new(
        ticket.run,
        ticket.step,
        ActionId::new(action),
        SlotIdx::new(0),
        &payload,
        contract,
        ticket,
    )
}

#[test]
fn register_and_resolve_action() {
    let mut registry = ActionRegistry::new();
    let contract = contract_fixture(10);
    assert_eq!(registry.register(contract), Ok(()));
    let resolved = registry.resolve_compile_time(ActionId::new(10));
    assert_eq!(resolved.map(|c| c.id), Ok(ActionId::new(10)));
}

#[test]
fn resolve_unknown_action_returns_error() {
    let registry = ActionRegistry::new();
    let result = registry.resolve_compile_time(ActionId::new(99));
    assert_eq!(
        result,
        Err(ActionError::UnknownAction {
            action: ActionId::new(99)
        })
    );
}

#[test]
fn dispatch_produces_suspended_outcome() -> ActionResult<()> {
    let mut registry = ActionRegistry::new();
    let contract = contract_fixture(5);
    assert_eq!(registry.register(contract), Ok(()));
    let input = input_fixture(5)?;
    let resolved = registry.resolve_compile_time(ActionId::new(5));
    assert_eq!(resolved.as_ref().map(|c| c.id), Ok(ActionId::new(5)));
    let contract = resolved?;
    assert_eq!(contract.id, ActionId::new(5));
    let result = registry.dispatch(&input, contract);
    match result {
        Ok(ActionOutcome::Suspended(ticket)) => {
            assert_eq!(ticket.action, ActionId::new(5));
        }
        other => assert_eq!(
            other,
            Ok(ActionOutcome::Suspended(ActionTicket {
                run: RunId::new(1),
                step: StepIdx::new(0),
                seq: SeqNo::new(0),
                action: ActionId::new(5),
                run_attempt: 1,
                attempt: 1,
                idempotency_key: 0,
                capacity: 1,
                fencing_token: 0,
            }))
        ),
    }
    Ok(())
}

#[test]
fn register_duplicate_returns_error() {
    let mut registry = ActionRegistry::new();
    let contract = contract_fixture(3);
    assert_eq!(registry.register(contract), Ok(()));
    let duplicate = contract_fixture(3);
    assert_eq!(
        registry.register(duplicate),
        Err(ActionError::DispatchFailed)
    );
}

#[test]
fn register_duplicate_name_returns_unknown_action() {
    let mut registry = ActionRegistry::new();
    assert_eq!(registry.register(contract_fixture(3)), Ok(()));

    let duplicate_name = ActionContract {
        id: ActionId::new(4),
        ..contract_fixture(3)
    };

    assert_eq!(
        registry.register(duplicate_name),
        Err(ActionError::UnknownAction {
            action: ActionId::new(4)
        })
    );
}

#[test]
fn default_registry_is_empty() {
    let registry = ActionRegistry::default();
    assert_eq!(registry.is_empty(), true);
}

#[test]
fn len_returns_zero_for_new_registry() {
    let registry = ActionRegistry::new();
    assert_eq!(registry.len(), 0);
}

#[test]
fn len_increases_after_register() {
    let mut registry = ActionRegistry::new();
    assert_eq!(registry.len(), 0);
    assert_eq!(registry.register(contract_fixture(1)), Ok(()));
    assert_eq!(registry.register(contract_fixture(5)), Ok(()));
    assert_eq!(registry.len(), 2);
}

#[test]
fn validate_input_bytes_rejects_when_max_input_bytes_is_zero() -> ActionResult<()> {
    let mut registry = ActionRegistry::new();
    let contract = ActionContract {
        id: ActionId::new(1),
        name: ActionName::new("test-action").unwrap(),
        input_slot_count: 1,
        output_slot_count: 0,
        max_input_bytes: 0,
        max_output_bytes: 0,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    };
    assert_eq!(registry.register(contract), Ok(()));
    let input = input_fixture(1)?;
    let resolved = registry.resolve_compile_time(ActionId::new(1));
    assert_eq!(resolved.as_ref().map(|c| c.id), Ok(ActionId::new(1)));
    let contract = resolved?;
    assert_eq!(contract.id, ActionId::new(1));
    let result = registry.dispatch(&input, contract);
    assert_eq!(
        result,
        Err(ActionError::PayloadTooLarge {
            max_bytes: 0,
            actual_bytes: 1
        })
    );
    Ok(())
}

#[test]
fn action_registry_resolve_returns_correct_contract() -> ActionResult<()> {
    let mut registry = ActionRegistry::new();
    let contract = contract_fixture(5);
    assert_eq!(registry.register(contract), Ok(()));
    let result = registry.resolve_compile_time(ActionId::new(5))?;
    assert_eq!(result.id, ActionId::new(5));
    assert_eq!(result.input_slot_count, 1);
    assert_eq!(result.output_slot_count, 1);
    assert_eq!(result.max_input_bytes, 1024);
    assert_eq!(result.max_output_bytes, 1024);
    Ok(())
}

#[test]
fn action_registry_register_fills_gaps() {
    let mut registry = ActionRegistry::new();
    assert_eq!(registry.register(contract_fixture(10)), Ok(()));
    assert_eq!(registry.len(), 1);
    let resolved = registry.resolve_compile_time(ActionId::new(10));
    assert_eq!(resolved.map(|c| c.id), Ok(ActionId::new(10)));
}

#[test]
fn action_registry_dispatch_rejects_mismatched_contract() -> ActionResult<()> {
    let mut registry = ActionRegistry::new();
    assert_eq!(registry.register(contract_fixture(5)), Ok(()));
    let input = input_fixture(5)?;
    let wrong_contract = ActionContract {
        id: ActionId::new(3),
        name: ActionName::new("test-action").unwrap(),
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    };
    let result = registry.dispatch(&input, &wrong_contract);
    assert_eq!(
        result,
        Err(ActionError::UnknownAction {
            action: ActionId::new(5)
        })
    );
    Ok(())
}

#[test]
fn action_registry_is_not_empty_after_register() {
    let mut registry = ActionRegistry::new();
    assert_eq!(registry.register(contract_fixture(1)), Ok(()));
    assert_eq!(registry.is_empty(), false);
}

#[test]
fn action_registry_new_default_matches_new() {
    let default = ActionRegistry::default();
    let new = ActionRegistry::new();
    assert_eq!(default.is_empty(), true);
    assert_eq!(new.is_empty(), true);
    assert_eq!(default.len(), 0);
    assert_eq!(new.len(), 0);
}

#[test]
fn action_registry_register_multiple_actions() {
    let mut registry = ActionRegistry::new();
    assert_eq!(registry.register(contract_fixture(0)), Ok(()));
    assert_eq!(registry.register(contract_fixture(1)), Ok(()));
    assert_eq!(registry.register(contract_fixture(2)), Ok(()));
    assert_eq!(
        registry
            .resolve_compile_time(ActionId::new(0))
            .map(|c| c.id),
        Ok(ActionId::new(0))
    );
    assert_eq!(
        registry
            .resolve_compile_time(ActionId::new(1))
            .map(|c| c.id),
        Ok(ActionId::new(1))
    );
    assert_eq!(
        registry
            .resolve_compile_time(ActionId::new(2))
            .map(|c| c.id),
        Ok(ActionId::new(2))
    );
    assert_eq!(registry.len(), 3);
}

#[test]
fn action_registry_resolve_unregistered_action_fails() {
    let mut registry = ActionRegistry::new();
    assert_eq!(registry.register(contract_fixture(0)), Ok(()));
    let result = registry.resolve_compile_time(ActionId::new(5));
    assert_eq!(
        result,
        Err(ActionError::UnknownAction {
            action: ActionId::new(5)
        })
    );
}

#[test]
fn action_registry_dispatch_with_correct_contract_succeeds() -> ActionResult<()> {
    let mut registry = ActionRegistry::new();
    assert_eq!(registry.register(contract_fixture(0)), Ok(()));
    let input = input_fixture(0)?;
    let contract = contract_fixture(0);
    let result = registry.dispatch(&input, &contract);
    match result {
        Ok(ActionOutcome::Suspended(ticket)) => {
            assert_eq!(ticket.action, ActionId::new(0));
        }
        other => {
            assert_eq!(
                other,
                Ok(ActionOutcome::Suspended(ActionTicket {
                    run: RunId::new(1),
                    step: StepIdx::new(0),
                    seq: SeqNo::new(0),
                    action: ActionId::new(0),
                    run_attempt: 1,
                    attempt: 1,
                    idempotency_key: 0,
                    capacity: 1,
                    fencing_token: 0,
                }))
            );
        }
    }
    Ok(())
}

#[test]
fn action_contract_fields_are_preserved() -> ActionResult<()> {
    let contract = ActionContract {
        id: ActionId::new(42),
        name: ActionName::new("test-action").unwrap(),
        input_slot_count: 3,
        output_slot_count: 2,
        max_input_bytes: 2048,
        max_output_bytes: 4096,
        timeout_ms: 10000,
        idempotency: Idempotency::IdempotentExternal,
        side_effect: SideEffect::Writes,
        retry_safety: RetrySafety::KeyRequired,
        required_capabilities: Box::new([]),
    };
    let mut registry = ActionRegistry::new();
    assert_eq!(registry.register(contract), Ok(()));
    let resolved = registry.resolve_compile_time(ActionId::new(42))?;
    assert_eq!(resolved.id, ActionId::new(42));
    assert_eq!(resolved.input_slot_count, 3);
    assert_eq!(resolved.output_slot_count, 2);
    assert_eq!(resolved.max_input_bytes, 2048);
    assert_eq!(resolved.max_output_bytes, 4096);
    assert_eq!(resolved.timeout_ms, 10000);
    assert_eq!(resolved.idempotency, Idempotency::IdempotentExternal);
    Ok(())
}

#[test]
fn action_registry_len_increases_with_gap() {
    let mut registry = ActionRegistry::new();
    assert_eq!(registry.register(contract_fixture(5)), Ok(()));
    assert_eq!(registry.len(), 1);
}

#[test]
fn action_registry_gap_slot_rejects_default_placeholder_id() {
    let mut registry = ActionRegistry::new();
    assert_eq!(registry.register(contract_fixture(5)), Ok(()));
    let result = registry.resolve_compile_time(ActionId::new(0));
    assert_eq!(
        result,
        Err(ActionError::UnknownAction {
            action: ActionId::new(0)
        })
    );
}

#[test]
fn action_registry_gap_slot_nondefault_id_fails() {
    let mut registry = ActionRegistry::new();
    assert_eq!(registry.register(contract_fixture(5)), Ok(()));
    let result = registry.resolve_compile_time(ActionId::new(3));
    assert_eq!(
        result,
        Err(ActionError::UnknownAction {
            action: ActionId::new(3)
        })
    );
}

#[test]
fn action_registry_dispatch_unknown_action_returns_exact_error_variant() -> ActionResult<()> {
    let registry = ActionRegistry::new();
    let input = input_fixture(99)?;
    let contract = contract_fixture(99);
    let result = registry.dispatch(&input, &contract);
    assert_eq!(
        result,
        Err(ActionError::UnknownAction {
            action: ActionId::new(99)
        })
    );
    Ok(())
}

#[test]
fn action_registry_register_then_reregister_same_id_returns_dispatch_failed() {
    let mut registry = ActionRegistry::new();
    assert_eq!(registry.register(contract_fixture(1)), Ok(()));
    let result = registry.register(contract_fixture(1));
    assert_eq!(result, Err(ActionError::DispatchFailed));
}

#[test]
fn action_registry_register_max_action_id_does_not_overflow() {
    let mut registry = ActionRegistry::new();
    let contract = ActionContract {
        id: ActionId::new(65534),
        name: ActionName::new("test-action").unwrap(),
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    };
    let result = registry.register(contract);
    assert_eq!(result, Ok(()));
    assert_eq!(registry.len(), 1);
}

#[test]
fn action_registry_validate_input_bytes_rejects_zero_with_slots() -> ActionResult<()> {
    let mut registry = ActionRegistry::new();
    let contract = ActionContract {
        id: ActionId::new(1),
        name: ActionName::new("test-action").unwrap(),
        input_slot_count: 1,
        output_slot_count: 0,
        max_input_bytes: 0,
        max_output_bytes: 0,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    };
    assert_eq!(registry.register(contract), Ok(()));
    let input = input_fixture(1)?;
    let resolved = registry.resolve_compile_time(ActionId::new(1));
    assert_eq!(resolved.as_ref().map(|c| c.id), Ok(ActionId::new(1)));
    let contract = resolved?;
    let result = registry.dispatch(&input, contract);
    assert_eq!(
        result,
        Err(ActionError::PayloadTooLarge {
            max_bytes: 0,
            actual_bytes: 1,
        })
    );
    Ok(())
}

#[test]
fn action_registry_dispatch_with_contract_zero_bytes_and_zero_slots_succeeds() -> ActionResult<()> {
    let mut registry = ActionRegistry::new();
    let contract = ActionContract {
        id: ActionId::new(2),
        name: ActionName::new("test-action").unwrap(),
        input_slot_count: 0,
        output_slot_count: 0,
        max_input_bytes: 0,
        max_output_bytes: 0,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    };
    assert_eq!(registry.register(contract), Ok(()));
    let input = input_fixture_with_contract(2, 0, &contract_fixture(2), ticket_fixture(2))?;
    let resolved = registry.resolve_compile_time(ActionId::new(2));
    assert_eq!(resolved.as_ref().map(|c| c.id), Ok(ActionId::new(2)));
    let contract = resolved?;
    let result = registry.dispatch(&input, contract);
    match result {
        Ok(ActionOutcome::Suspended(_)) => {}
        other => {
            assert_eq!(
                other,
                Ok(ActionOutcome::Suspended(ActionTicket {
                    run: RunId::new(1),
                    step: StepIdx::new(0),
                    seq: SeqNo::new(0),
                    action: ActionId::new(2),
                    run_attempt: 1,
                    attempt: 1,
                    idempotency_key: 0,
                    capacity: 1,
                    fencing_token: 0,
                }))
            );
        }
    }
    Ok(())
}

#[test]
fn action_registry_resolve_after_many_registrations_finds_correct_action() -> ActionResult<()> {
    let mut registry = ActionRegistry::new();
    assert_eq!(registry.register(contract_fixture(0)), Ok(()));
    assert_eq!(registry.register(contract_fixture(5)), Ok(()));
    assert_eq!(registry.register(contract_fixture(10)), Ok(()));
    assert_eq!(registry.register(contract_fixture(20)), Ok(()));
    let result = registry.resolve_compile_time(ActionId::new(10))?;
    assert_eq!(result.id, ActionId::new(10));
    assert_eq!(result.input_slot_count, 1);
    Ok(())
}

#[test]
fn registered_contracts_returns_only_real_contracts_sorted_by_action_id() {
    let mut registry = ActionRegistry::new();
    assert_eq!(registry.register(contract_fixture(10)), Ok(()));
    assert_eq!(registry.register(contract_fixture(2)), Ok(()));
    assert_eq!(registry.register(contract_fixture(5)), Ok(()));

    let listed: Vec<ActionId> = registry
        .registered_contracts()
        .iter()
        .map(|contract| contract.id)
        .collect();

    assert_eq!(
        listed,
        vec![ActionId::new(2), ActionId::new(5), ActionId::new(10)]
    );
    assert_eq!(registry.len(), 3);
}

#[test]
fn action_registry_dispatch_returns_ticket_with_correct_action_from_input() -> ActionResult<()> {
    let mut registry = ActionRegistry::new();
    assert_eq!(registry.register(contract_fixture(3)), Ok(()));
    let ticket = ActionTicket {
        run: RunId::new(77),
        step: StepIdx::new(5),
        seq: SeqNo::new(10),
        action: ActionId::new(3),
        run_attempt: 1,
        attempt: 2,
        idempotency_key: 99,
        capacity: 1,
        fencing_token: 0,
    };
    let input = input_fixture_with_contract(3, 1, &contract_fixture(3), ticket)?;
    let resolved = registry.resolve_compile_time(ActionId::new(3));
    assert_eq!(resolved.as_ref().map(|c| c.id), Ok(ActionId::new(3)));
    let contract = resolved?;
    let result = registry.dispatch(&input, contract);
    match result {
        Ok(ActionOutcome::Suspended(ticket)) => {
            assert_eq!(ticket.action, ActionId::new(3));
            assert_eq!(ticket.run, RunId::new(77));
            assert_eq!(ticket.step, StepIdx::new(5));
            assert_eq!(ticket.seq, SeqNo::new(10));
            assert_eq!(ticket.attempt, 2);
            assert_eq!(ticket.idempotency_key, 99);
        }
        other => {
            assert_eq!(
                other,
                Ok(ActionOutcome::Suspended(ActionTicket {
                    run: RunId::new(0),
                    step: StepIdx::new(0),
                    seq: SeqNo::new(0),
                    action: ActionId::new(0),
                    run_attempt: 0,
                    attempt: 0,
                    idempotency_key: 0,
                    capacity: 1,
                    fencing_token: 0,
                }))
            );
        }
    }
    Ok(())
}

#[test]
fn idempotency_tracker_new_is_empty() {
    use crate::idempotency::IdempotencyTracker;
    let tracker = IdempotencyTracker::with_default_capacity();
    assert_eq!(tracker.is_empty(), true);
    assert_eq!(tracker.len(), 0);
}

#[test]
fn idempotency_tracker_record_completion_succeeds() {
    use crate::idempotency::IdempotencyTracker;
    let mut tracker = IdempotencyTracker::with_default_capacity();
    let ticket = ActionTicket {
        run: RunId::new(0),
        step: StepIdx::new(0),
        seq: SeqNo::new(0),
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 0,
        idempotency_key: 42,
        capacity: 1,
        fencing_token: 0,
    };
    assert_eq!(tracker.mark_completed(&ticket), Ok(()));
    assert_eq!(tracker.is_completed(&ticket), true);
    assert_eq!(tracker.len(), 1);
}

#[test]
fn idempotency_tracker_duplicate_completion_returns_error() {
    use crate::idempotency::IdempotencyTracker;
    let mut tracker = IdempotencyTracker::with_default_capacity();
    let ticket = ActionTicket {
        run: RunId::new(0),
        step: StepIdx::new(0),
        seq: SeqNo::new(0),
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 0,
        idempotency_key: 99,
        capacity: 1,
        fencing_token: 0,
    };
    assert_eq!(tracker.mark_completed(&ticket), Ok(()));
    assert_eq!(
        tracker.mark_completed(&ticket),
        Err(ActionError::CompletionAlreadyRecorded)
    );
}

#[test]
fn idempotency_tracker_different_keys_are_independent() {
    use crate::idempotency::IdempotencyTracker;
    let mut tracker = IdempotencyTracker::with_default_capacity();
    let ticket_a = ActionTicket {
        run: RunId::new(0),
        step: StepIdx::new(0),
        seq: SeqNo::new(0),
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 0,
        idempotency_key: 1,
        capacity: 1,
        fencing_token: 0,
    };
    let ticket_b = ActionTicket {
        run: RunId::new(0),
        step: StepIdx::new(0),
        seq: SeqNo::new(0),
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 0,
        idempotency_key: 2,
        capacity: 1,
        fencing_token: 0,
    };
    let ticket_c = ActionTicket {
        run: RunId::new(0),
        step: StepIdx::new(0),
        seq: SeqNo::new(0),
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 0,
        idempotency_key: 3,
        capacity: 1,
        fencing_token: 0,
    };
    assert_eq!(tracker.mark_completed(&ticket_a), Ok(()));
    assert_eq!(tracker.mark_completed(&ticket_b), Ok(()));
    assert_eq!(tracker.is_completed(&ticket_a), true);
    assert_eq!(tracker.is_completed(&ticket_b), true);
    assert_eq!(tracker.is_completed(&ticket_c), false);
    assert_eq!(tracker.len(), 2);
}

#[test]
fn idempotency_tracker_default_matches_new() {
    use crate::idempotency::IdempotencyTracker;
    let default = IdempotencyTracker::default();
    let new = IdempotencyTracker::with_default_capacity();
    assert_eq!(default.len(), new.len());
    assert_eq!(default.is_empty(), new.is_empty());
}

#[test]
fn action_input_new_rejects_oversized_actual_payload() {
    let contract = ActionContract {
        max_input_bytes: 4,
        ..contract_fixture(7)
    };
    let payload = [0u8, 1, 2, 3, 4];

    assert_eq!(
        ActionInput::new(
            RunId::new(1),
            StepIdx::new(0),
            ActionId::new(7),
            SlotIdx::new(0),
            &payload,
            &contract,
            ticket_fixture(7),
        ),
        Err(ActionError::PayloadTooLarge {
            max_bytes: 4,
            actual_bytes: 5,
        })
    );
}

#[test]
fn action_input_new_rejects_contract_for_different_action() {
    let contract = contract_fixture(8);
    let payload = [0u8];
    let result = ActionInput::new(
        RunId::new(1),
        StepIdx::new(0),
        ActionId::new(9),
        SlotIdx::new(0),
        &payload,
        &contract,
        ticket_fixture(9),
    );

    assert_eq!(result, Err(ActionError::InvalidTicket));
}

#[test]
fn validate_input_bytes_rejects_positive_limit_overflow() -> ActionResult<()> {
    let mut registry = ActionRegistry::new();
    let contract = ActionContract {
        max_input_bytes: 4,
        ..contract_fixture(6)
    };
    assert_eq!(registry.register(contract), Ok(()));
    let loose_contract = ActionContract {
        max_input_bytes: 5,
        ..contract_fixture(6)
    };
    let input = input_fixture_with_contract(6, 5, &loose_contract, ticket_fixture(6))?;
    let resolved = registry.resolve_compile_time(ActionId::new(6));
    assert_eq!(resolved.as_ref().map(|c| c.id), Ok(ActionId::new(6)));
    let contract = resolved?;
    assert_eq!(contract.id, ActionId::new(6));

    assert_eq!(
        registry.dispatch(&input, contract),
        Err(ActionError::PayloadTooLarge {
            max_bytes: 4,
            actual_bytes: 5,
        })
    );
    Ok(())
}

#[test]
fn len_counts_registered_actions_not_sparse_slots_vb_atmh2() {
    let mut registry = ActionRegistry::new();
    let high_id: u16 = 1000;
    assert_eq!(registry.register(contract_fixture(high_id)), Ok(()));
    assert_eq!(registry.len(), 1);
}

#[test]
fn dispatch_preserves_ticket_capacity_and_fencing_token() -> ActionResult<()> {
    let mut registry = ActionRegistry::new();
    let contract = contract_fixture(12);
    assert_eq!(registry.register(contract.clone()), Ok(()));
    let ticket = ActionTicket {
        run: RunId::new(42),
        step: StepIdx::new(2),
        seq: SeqNo::new(9),
        action: ActionId::new(12),
        run_attempt: 3,
        attempt: 4,
        idempotency_key: 777,
        capacity: 8,
        fencing_token: 99_001,
    };
    let input = input_fixture_with_contract(12, 1, &contract, ticket)?;
    let outcome = registry.dispatch(&input, &contract)?;
    assert_eq!(outcome, ActionOutcome::Suspended(ticket));
    Ok(())
}

#[test]
fn rejected_duplicate_name_does_not_grow_slot_table() {
    let mut registry = ActionRegistry::new();
    assert_eq!(registry.register(contract_fixture(1)), Ok(()));
    let slots_before = registry.slots.len();

    let duplicate_name = ActionContract {
        id: ActionId::new(10_000),
        ..contract_fixture(1)
    };
    assert_eq!(
        registry.register(duplicate_name),
        Err(ActionError::UnknownAction {
            action: ActionId::new(10_000)
        })
    );
    assert_eq!(registry.slots.len(), slots_before);
    assert_eq!(registry.len(), 1);
}
