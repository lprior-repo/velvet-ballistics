#[test]
fn validate_key_ingredients_clean_slots_pass() -> Result<(), Box<dyn std::error::Error>> {
    let frame = RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 2);
    check_condition!(frame.is_ok());
    let mut frame = frame?;
    check_condition!(
        frame
            .write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(10), Taint::Clean)
            .is_ok()
    );
    check_condition!(
        frame
            .write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(20), Taint::Clean)
            .is_ok()
    );
    let key_slots = [SlotIdx::new(0), SlotIdx::new(1)];
    let result = validate_idempotency_key_ingredients(&key_slots, &frame);
    check_assert_eq!(result, Ok(()));
    Ok(())
}

#[test]
fn validate_key_ingredients_uninitialized_slot_rejected() -> Result<(), Box<dyn std::error::Error>>
{
    let frame = RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 2);
    check_condition!(frame.is_ok());
    let frame = frame?;
    let key_slots = [SlotIdx::new(0)];
    let result = validate_idempotency_key_ingredients(&key_slots, &frame);
    check_assert_eq!(result, Err(IdempotencyViolation::UnavailableKeySlot(0)));
    Ok(())
}

#[test]
fn validate_key_ingredients_out_of_bounds_slot_rejected() -> Result<(), Box<dyn std::error::Error>>
{
    let frame = RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 1);
    check_condition!(frame.is_ok());
    let frame = frame?;
    let key_slots = [SlotIdx::new(2)];
    let result = validate_idempotency_key_ingredients(&key_slots, &frame);
    check_assert_eq!(result, Err(IdempotencyViolation::UnavailableKeySlot(2)));
    Ok(())
}

#[test]
fn validate_key_ingredients_derived_secret_rejected() -> Result<(), Box<dyn std::error::Error>> {
    let frame = RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 2);
    check_condition!(frame.is_ok());
    let mut frame = frame?;
    let write_result = frame.write_slot_with_taint(
        SlotIdx::new(1),
        SlotValue::I64(99),
        Taint::DerivedFromSecret,
    );
    check_condition!(write_result.is_ok());
    let key_slots = [SlotIdx::new(1)];
    let result = validate_idempotency_key_ingredients(&key_slots, &frame);
    check_assert_eq!(result, Err(IdempotencyViolation::SecretInKey(1)));
    Ok(())
}

#[test]
fn action_contract_serializes_with_new_fields() -> Result<(), Box<dyn std::error::Error>> {
    let contract = ActionContract {
        id: ActionId::new(1),
        name: ActionName::new("test-action")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::IdempotentExternal,
        side_effect: SideEffect::Writes,
        retry_safety: RetrySafety::KeyRequired,
        required_capabilities: Box::new([]),
    };
    let bytes = postcard::to_allocvec(&contract);
    check_condition!(bytes.is_ok(), "postcard serialization should succeed");
    let bytes = bytes?;
    let recovered: Result<ActionContract, _> = postcard::from_bytes(&bytes);
    check_condition!(recovered.is_ok(), "postcard deserialization should succeed");
    let recovered = recovered?;
    check_assert_eq!(recovered.id, contract.id);
    check_assert_eq!(recovered.side_effect, contract.side_effect);
    check_assert_eq!(recovered.retry_safety, contract.retry_safety);
    Ok(())
}

#[test]
fn side_effect_is_copy() {
    let a = SideEffect::Writes;
    let b = a;
    assert_eq!(a, b);
}

#[test]
fn retry_safety_is_copy() {
    let a = RetrySafety::KeyRequired;
    let b = a;
    assert_eq!(a, b);
}
