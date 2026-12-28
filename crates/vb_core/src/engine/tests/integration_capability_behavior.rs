#![forbid(unsafe_code)]

use crate::action::{
    ActionContract, ActionName, Idempotency, IdempotencyViolation, RetrySafety, SideEffect,
    validate_idempotency_key_ingredients,
};
use crate::capability::{Capability, CapabilitySet};
use crate::frame::RunFrame;
use crate::ids::{ActionId, RunId, SlotIdx, StepIdx};
use crate::value::{SlotValue, Taint};

fn cap(name: &str, action: ActionId) -> Capability {
    Capability::new(name.into(), action)
}

fn test_frame(slot_count: u16, step_count: u16) -> Result<RunFrame, String> {
    RunFrame::new(RunId::new(1), StepIdx::new(0), step_count, slot_count)
        .map_err(|e| format!("test frame construction: {e:?}"))
}

fn ensure_equal<T: core::fmt::Debug + PartialEq>(actual: T, expected: T) -> Result<(), String> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!("expected {expected:?}, found {actual:?}"))
    }
}

#[test]
fn capability_grant_valid_scope_and_action_returns_true() -> Result<(), String> {
    let action = ActionId::new(1);
    let grant = cap("network.http", action);
    let required = cap("network.http", action);
    let set = CapabilitySet::from_grants(Box::new([grant]));
    ensure_equal(set.grants(&required), true)
}

#[test]
fn capability_grant_valid_action_but_wrong_name_returns_false() -> Result<(), String> {
    let action = ActionId::new(1);
    let grant = cap("network.http", action);
    let required = cap("storage.s3", action);
    let set = CapabilitySet::from_grants(Box::new([grant]));
    ensure_equal(set.grants(&required), false)
}

#[test]
fn capability_check_has_capability_when_exact_match() -> Result<(), String> {
    let action = ActionId::new(7);
    let set = CapabilitySet::from_grants(Box::new([cap("secrets.read", action)]));
    ensure_equal(set.grants(&cap("secrets.read", action)), true)
}

#[test]
fn capability_check_missing_capability_when_action_mismatch() -> Result<(), String> {
    let set = CapabilitySet::from_grants(Box::new([cap("secrets.read", ActionId::new(7))]));
    ensure_equal(set.grants(&cap("secrets.read", ActionId::new(8))), false)
}

#[test]
fn capability_check_missing_capability_when_name_mismatch() -> Result<(), String> {
    let action = ActionId::new(7);
    let set = CapabilitySet::from_grants(Box::new([cap("network", action)]));
    ensure_equal(set.grants(&cap("secrets", action)), false)
}

#[test]
fn capability_check_missing_capability_when_both_mismatch() -> Result<(), String> {
    let set = CapabilitySet::from_grants(Box::new([cap("network", ActionId::new(1))]));
    ensure_equal(set.grants(&cap("secrets", ActionId::new(2))), false)
}

#[test]
fn capability_revocation_via_reconstruction_of_empty_set() -> Result<(), String> {
    let action = ActionId::new(1);
    let granted = CapabilitySet::from_grants(Box::new([cap("network", action)]));
    ensure_equal(granted.grants(&cap("network", action)), true)?;
    let revoked = CapabilitySet::empty();
    ensure_equal(revoked.grants(&cap("network", action)), false)
}

#[test]
fn capability_revocation_via_reconstruction_with_different_grants() -> Result<(), String> {
    let action_a = ActionId::new(1);
    let action_b = ActionId::new(2);
    let original = CapabilitySet::from_grants(Box::new([
        cap("network", action_a),
        cap("secrets", action_a),
    ]));
    ensure_equal(original.grants(&cap("network", action_a)), true)?;
    ensure_equal(original.grants(&cap("secrets", action_a)), true)?;
    let modified = CapabilitySet::from_grants(Box::new([cap("secrets", action_b)]));
    ensure_equal(modified.grants(&cap("network", action_a)), false)?;
    ensure_equal(modified.grants(&cap("secrets", action_b)), true)
}

#[test]
fn capability_scope_narrow_grant_does_not_match_broad_required() -> Result<(), String> {
    let action = ActionId::new(1);
    let set = CapabilitySet::from_grants(Box::new([cap("net", action)]));
    ensure_equal(set.grants(&cap("network", action)), false)
}

#[test]
fn capability_scope_broad_grant_does_not_match_narrow_required() -> Result<(), String> {
    let action = ActionId::new(1);
    let set = CapabilitySet::from_grants(Box::new([cap("network.http.get", action)]));
    ensure_equal(set.grants(&cap("network", action)), false)
}

#[test]
fn capability_exact_match_grants_even_with_dotted_names() -> Result<(), String> {
    let action = ActionId::new(3);
    let grant = cap("a.b.c", action);
    let required = cap("a.b.c", action);
    let set = CapabilitySet::from_grants(Box::new([grant]));
    ensure_equal(set.grants(&required), true)
}

#[test]
fn capability_scope_multiple_grants_first_fails_second_matches() -> Result<(), String> {
    let action = ActionId::new(1);
    let set = CapabilitySet::from_grants(Box::new([cap("wrong", action), cap("correct", action)]));
    ensure_equal(set.grants(&cap("correct", action)), true)?;
    ensure_equal(set.grants(&cap("wrong", action)), true)
}

#[test]
fn capability_opaque_dotted_names_parent_does_not_grant_child() -> Result<(), String> {
    let action = ActionId::new(1);
    let set = CapabilitySet::from_grants(Box::new([cap("network", action)]));
    ensure_equal(set.grants(&cap("network.github", action)), false)
}

#[test]
fn capability_opaque_dotted_names_child_does_not_grant_parent() -> Result<(), String> {
    let action = ActionId::new(1);
    let set = CapabilitySet::from_grants(Box::new([cap("network.github", action)]));
    ensure_equal(set.grants(&cap("network", action)), false)
}

#[test]
fn capability_opaque_dotted_names_siblings_do_not_cross_grant() -> Result<(), String> {
    let action = ActionId::new(1);
    let set = CapabilitySet::from_grants(Box::new([cap("network.http", action)]));
    ensure_equal(set.grants(&cap("network.github", action)), false)
}

#[test]
fn capability_expiration_api_note_no_time_fields_on_capability() {
    let c = cap("network", ActionId::new(1));
    assert_eq!(c.name(), "network");
    assert_eq!(c.action_id(), ActionId::new(1));
}

#[test]
fn capability_serialization_roundtrip_preserves_all_fields() -> Result<(), String> {
    let original = cap("network.http.post", ActionId::new(42));
    let bytes = postcard::to_allocvec(&original).map_err(|e| e.to_string())?;
    let recovered: Capability = postcard::from_bytes(&bytes).map_err(|e| e.to_string())?;
    ensure_equal(recovered.name(), original.name())?;
    ensure_equal(recovered.action_id(), original.action_id())?;
    ensure_equal(recovered, original)
}

#[test]
fn capability_set_serialization_roundtrip() -> Result<(), String> {
    let original = CapabilitySet::from_grants(Box::new([
        cap("network", ActionId::new(1)),
        cap("secrets.read", ActionId::new(2)),
        cap("storage.s3", ActionId::new(3)),
    ]));
    let bytes = postcard::to_allocvec(&original).map_err(|e| e.to_string())?;
    let recovered: CapabilitySet = postcard::from_bytes(&bytes).map_err(|e| e.to_string())?;
    ensure_equal(recovered.len(), original.len())?;
    ensure_equal(recovered.is_empty(), original.is_empty())?;
    ensure_equal(recovered.grants(&cap("network", ActionId::new(1))), true)?;
    ensure_equal(
        recovered.grants(&cap("secrets.read", ActionId::new(2))),
        true,
    )?;
    ensure_equal(recovered.grants(&cap("storage.s3", ActionId::new(3))), true)?;
    ensure_equal(recovered.grants(&cap("absent", ActionId::new(1))), false)?;
    ensure_equal(recovered, original)
}

#[test]
fn capability_postcard_roundtrip_empty_name() -> Result<(), String> {
    let original = cap("", ActionId::new(0));
    let bytes = postcard::to_allocvec(&original).map_err(|e| e.to_string())?;
    let recovered: Capability = postcard::from_bytes(&bytes).map_err(|e| e.to_string())?;
    ensure_equal(recovered, original)
}

#[test]
fn capability_postcard_roundtrip_max_action_id() -> Result<(), String> {
    let original = cap("long.capability.name.here", ActionId::new(u16::MAX));
    let bytes = postcard::to_allocvec(&original).map_err(|e| e.to_string())?;
    let recovered: Capability = postcard::from_bytes(&bytes).map_err(|e| e.to_string())?;
    ensure_equal(recovered, original)
}

#[test]
fn capability_and_idempotency_are_independent_correctness_dimensions() -> Result<(), String> {
    let required_cap = cap("network", ActionId::new(10));
    let contract = ActionContract {
        id: ActionId::new(10),
        name: ActionName::new("test-action").map_err(|e| format!("{e:?}"))?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 1000,
        idempotency: Idempotency::IdempotentExternal,
        side_effect: SideEffect::Writes,
        retry_safety: RetrySafety::KeyRequired,
        required_capabilities: Box::new([required_cap]),
    };
    let cap_set = CapabilitySet::from_grants(Box::new([cap("network", ActionId::new(10))]));
    ensure_equal(cap_set.grants(&cap("network", ActionId::new(10))), true)?;
    let mut frame = test_frame(2, 2)?;
    frame
        .write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(1), Taint::Clean)
        .map_err(|e| format!("fixture write failed: {e:?}"))?;
    let key_slots = [SlotIdx::new(0)];
    let idem_result = validate_idempotency_key_ingredients(&key_slots, &frame);
    ensure_equal(idem_result, Ok(()))?;
    ensure_equal(contract.required_capabilities.len(), 1)
}

#[test]
fn capability_grants_while_idempotency_fails_with_secret_key() -> Result<(), String> {
    let contract = ActionContract {
        id: ActionId::new(11),
        name: ActionName::new("test-action").map_err(|e| format!("{e:?}"))?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 1000,
        idempotency: Idempotency::IdempotentExternal,
        side_effect: SideEffect::Writes,
        retry_safety: RetrySafety::KeyRequired,
        required_capabilities: Box::new([cap("network", ActionId::new(11))]),
    };
    let cap_set = CapabilitySet::from_grants(contract.required_capabilities);
    ensure_equal(cap_set.grants(&cap("network", ActionId::new(11))), true)?;
    let mut frame = test_frame(2, 2)?;
    frame
        .write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(1), Taint::Secret)
        .map_err(|e| format!("fixture write failed: {e:?}"))?;
    let key_slots = [SlotIdx::new(0)];
    let idem_result = validate_idempotency_key_ingredients(&key_slots, &frame);
    ensure_equal(idem_result, Err(IdempotencyViolation::SecretInKey(0)))
}

#[test]
fn taint_validation_secret_key_rejected() -> Result<(), String> {
    let mut frame = test_frame(2, 2)?;
    let wr = frame.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(42), Taint::Secret);
    check_condition!(wr.is_ok());
    let key_slots = [SlotIdx::new(0)];
    ensure_equal(
        validate_idempotency_key_ingredients(&key_slots, &frame),
        Err(IdempotencyViolation::SecretInKey(0)),
    )
}

#[test]
fn taint_validation_derived_from_secret_key_rejected() -> Result<(), String> {
    let mut frame = test_frame(2, 2)?;
    let wr = frame.write_slot_with_taint(
        SlotIdx::new(1),
        SlotValue::I64(99),
        Taint::DerivedFromSecret,
    );
    check_condition!(wr.is_ok());
    let key_slots = [SlotIdx::new(1)];
    ensure_equal(
        validate_idempotency_key_ingredients(&key_slots, &frame),
        Err(IdempotencyViolation::SecretInKey(1)),
    )
}

#[test]
fn taint_validation_random_key_rejected() -> Result<(), String> {
    let mut frame = test_frame(2, 2)?;
    let wr = frame.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(1), Taint::Random);
    check_condition!(wr.is_ok());
    let key_slots = [SlotIdx::new(0)];
    ensure_equal(
        validate_idempotency_key_ingredients(&key_slots, &frame),
        Err(IdempotencyViolation::RandomInKey(0)),
    )
}

#[test]
fn taint_validation_time_dependent_key_rejected() -> Result<(), String> {
    let mut frame = test_frame(2, 2)?;
    let wr = frame.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(1), Taint::TimeDependent);
    check_condition!(wr.is_ok());
    let key_slots = [SlotIdx::new(0)];
    ensure_equal(
        validate_idempotency_key_ingredients(&key_slots, &frame),
        Err(IdempotencyViolation::TimeInKey(0)),
    )
}

#[test]
fn taint_validation_clean_key_passes() -> Result<(), String> {
    let mut frame = test_frame(2, 2)?;
    let wr = frame.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(10), Taint::Clean);
    check_condition!(wr.is_ok());
    let key_slots = [SlotIdx::new(0)];
    ensure_equal(
        validate_idempotency_key_ingredients(&key_slots, &frame),
        Ok(()),
    )
}

#[test]
fn taint_validation_mixed_key_first_clean_second_secret_short_circuits_on_secret()
-> Result<(), String> {
    let mut frame = test_frame(4, 2)?;
    frame
        .write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(1), Taint::Clean)
        .map_err(|e| format!("fixture write failed: {e:?}"))?;
    frame
        .write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(2), Taint::Secret)
        .map_err(|e| format!("fixture write failed: {e:?}"))?;
    let key_slots = [SlotIdx::new(0), SlotIdx::new(1)];
    ensure_equal(
        validate_idempotency_key_ingredients(&key_slots, &frame),
        Err(IdempotencyViolation::SecretInKey(1)),
    )
}

#[test]
fn taint_validation_first_of_two_both_secret_short_circuits_on_first() -> Result<(), String> {
    let mut frame = test_frame(4, 2)?;
    frame
        .write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(1), Taint::Secret)
        .map_err(|e| format!("fixture write failed: {e:?}"))?;
    frame
        .write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(2), Taint::Random)
        .map_err(|e| format!("fixture write failed: {e:?}"))?;
    let key_slots = [SlotIdx::new(0), SlotIdx::new(1)];
    ensure_equal(
        validate_idempotency_key_ingredients(&key_slots, &frame),
        Err(IdempotencyViolation::SecretInKey(0)),
    )
}

#[test]
fn capability_set_empty_len_zero_and_is_empty() -> Result<(), String> {
    let set = CapabilitySet::empty();
    ensure_equal(set.len(), 0)?;
    ensure_equal(set.is_empty(), true)
}

#[test]
fn capability_set_with_single_grant_has_len_one_and_not_empty() -> Result<(), String> {
    let set = CapabilitySet::from_grants(Box::new([cap("network", ActionId::new(1))]));
    ensure_equal(set.len(), 1)?;
    ensure_equal(set.is_empty(), false)
}

#[test]
fn capability_set_with_zero_grants_is_empty() -> Result<(), String> {
    let set = CapabilitySet::from_grants(Box::new([]));
    ensure_equal(set.len(), 0)?;
    ensure_equal(set.is_empty(), true)
}

#[test]
fn capability_set_empty_name_grant_denies_all() -> Result<(), String> {
    let set = CapabilitySet::from_grants(Box::new([cap("", ActionId::new(1))]));
    ensure_equal(set.grants(&cap("network", ActionId::new(1))), false)?;
    ensure_equal(set.grants(&cap("", ActionId::new(1))), false)?;
    ensure_equal(set.grants(&cap("", ActionId::new(0))), false)
}

#[test]
fn capability_set_different_actions_no_cross_grant() -> Result<(), String> {
    let set = CapabilitySet::from_grants(Box::new([cap("resource", ActionId::new(1))]));
    ensure_equal(set.grants(&cap("resource", ActionId::new(2))), false)?;
    ensure_equal(set.grants(&cap("resource", ActionId::new(0))), false)?;
    ensure_equal(set.grants(&cap("other", ActionId::new(1))), false)
}

#[test]
fn capability_set_large_valid_grants() -> Result<(), String> {
    let mut caps = Vec::new();
    for i in 0..50_u16 {
        caps.push(cap("action", ActionId::new(i)));
    }
    let set = CapabilitySet::from_grants(caps.into_boxed_slice());
    ensure_equal(set.len(), 50)?;
    ensure_equal(set.grants(&cap("action", ActionId::new(0))), true)?;
    ensure_equal(set.grants(&cap("action", ActionId::new(49))), true)?;
    ensure_equal(set.grants(&cap("action", ActionId::new(50))), false)?;
    ensure_equal(set.grants(&cap("different", ActionId::new(0))), false)?;
    Ok(())
}

#[test]
fn capability_set_identical_grants_multiple_times_still_grants_once() -> Result<(), String> {
    let set = CapabilitySet::from_grants(Box::new([
        cap("network", ActionId::new(1)),
        cap("network", ActionId::new(1)),
        cap("network", ActionId::new(1)),
    ]));
    ensure_equal(set.len(), 3)?;
    ensure_equal(set.grants(&cap("network", ActionId::new(1))), true)
}
