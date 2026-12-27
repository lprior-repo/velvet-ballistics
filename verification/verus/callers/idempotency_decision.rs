const CALLS: [&str; 1] = ["repeat_safety::admits"];

#[path = "crates/vb_storage/src/admission.rs"]
mod admission {
fn validate_idempotency_contracts(action_contracts: &[ActionContract]) -> Result<(), JournalError> {
    for contract in action_contracts {
        if !is_contract_idempotency_accepted(contract) {
            return Err(JournalError::ArtifactMalformed);
        }
    }
    Ok(())
}

fn is_contract_idempotency_accepted(contract: &ActionContract) -> bool {
    repeat_safety::admits(
        contract.side_effect != SideEffect::None,
        matches!(
            contract.retry_safety,
            RetrySafety::Safe | RetrySafety::KeyRequired
        ),
        contract.idempotency == Idempotency::IdempotentExternal,
    )
}

}
