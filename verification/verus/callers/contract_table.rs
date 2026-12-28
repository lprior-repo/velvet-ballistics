const CALLS: [&str; 2] = ["contract_table::is_in_place", "contract_table::may_bind"];

#[path = "crates/vb_runtime/src/shard/contract_validation.rs"]
mod contract_validation {

fn check_dense_index(contracts: &[ActionContract]) -> RuntimeResult<()> {
    for (index, contract) in contracts.iter().enumerate() {
        let expected_id = ActionId::new(u16::try_from(index).map_err(|_| {
            RuntimeError::ContractValidationError {
                action: contract.id,
                error: "contract index exceeds ActionId range".to_string(),
            }
        })?);
        if !contract_table::is_in_place(index, contract.id.get()) {
            return Err(index_mismatch(index, contract.id, expected_id));
        }
    }
    Ok(())
}

pub fn validate_contract_ids(contracts: &[ActionContract]) -> RuntimeResult<()> {
    check_duplicate_ids(contracts)?;
    check_empty_names(contracts)?;
    check_dense_index(contracts)?;
    Ok(())
}

pub fn validate_workflow_action_binding(
    workflow: &CompiledWorkflow,
    contracts: &[ActionContract],
) -> RuntimeResult<()> {
    for step in 0u16..workflow.node_count() {
        let step_idx = vb_core::ids::StepIdx::new(step);
        let Some(node) = workflow.node(step_idx) else {
            continue;
        };
        if let vb_core::workflow::CompiledNodeKind::Do { action, .. } = node.kind {
            let retry_required = node.retry.is_some_and(|policy| policy.max_attempts > 1);
            validate_action_binding(action, retry_required, contracts)?;
        }
    }
    Ok(())
}

fn validate_action_binding(
    action: ActionId,
    retry_required: bool,
    contracts: &[ActionContract],
) -> RuntimeResult<()> {
    let contract = action_contract(action, contracts)?;
    if !contract_table::may_bind(retry_required, contract_promise(contract)) {
        return Err(RuntimeError::ContractValidationError {
            action,
            error: "retry requires an idempotent retry-safe action contract".into(),
        });
    }
    Ok(())
}

fn action_contract(
    action: ActionId,
    contracts: &[ActionContract],
) -> RuntimeResult<&ActionContract> {
    let action_index = usize::from(action.get());
    let contract =
        contracts
            .get(action_index)
            .ok_or_else(|| RuntimeError::ContractValidationError {
                action,
                error: "no contract for workflow Do action".to_string(),
            })?;
    if !contract_table::is_in_place(action_index, contract.id.get()) {
        return Err(RuntimeError::ContractValidationError {
            action,
            error: "contract ID mismatch for workflow Do action".to_string(),
        });
    }
    Ok(contract)
}

fn contract_promise(contract: &ActionContract) -> Promise {
    Promise {
        allowed: matches!(
            contract.retry_safety,
            vb_core::action::RetrySafety::Safe | vb_core::action::RetrySafety::KeyRequired
        ),
        harmless: matches!(
            contract.idempotency,
            vb_core::action::Idempotency::DeterministicPure
                | vb_core::action::Idempotency::IdempotentExternal
        ),
    }
}
}
