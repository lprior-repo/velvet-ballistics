const CALLS: [&str; 4] = ["dispatch_guard::input_fits", "dispatch_guard::identity", "dispatch_guard::another", "dispatch_guard::permits"];

#[path = "crates/vb_runtime/src/action.rs"]
mod action {
impl ActionRegistry {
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

}
}

#[path = "crates/vb_runtime/src/action.rs"]
mod action {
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

}

#[path = "crates/vb_runtime/src/engine/action/mod.rs"]
mod action_dispatch {
fn resolve_registry_contract(
    action: ActionId,
    registry_contracts: &[ActionContract],
) -> RuntimeEngineResult<&ActionContract> {
    registry_contracts
        .get(usize::from(action.get()))
        .filter(|contract| dispatch_guard::identity(contract.id.get(), action.get()))
        .ok_or_else(|| ActionError::UnknownAction { action }.into())
}

pub fn resolve_contract(
    action: ActionId,
    contracts: &[ActionContract],
) -> RuntimeEngineResult<&ActionContract> {
    let index = usize::from(action.get());
    contracts
        .get(index)
        .filter(|c| dispatch_guard::identity(c.id.get(), action.get()))
        .ok_or(ActionError::UnknownAction { action })
        .map_err(RuntimeEngineError::Action)
}

fn validate_action_input(
    step: StepIdx,
    contract: &ActionContract,
    input_taint: Taint,
) -> RuntimeEngineResult<()> {
    if !dispatch_guard::permits(
        contract.idempotency == Idempotency::DeterministicPure,
        input_taint == Taint::Clean,
    ) {
        return Err(RuntimeEngineError::TaintViolation { step });
    }
    Ok(())
}

fn validate_output_taint(
    step: StepIdx,
    input_taint: Taint,
    output_taint: Taint,
) -> RuntimeEngineResult<()> {
    if !dispatch_guard::permits(output_taint == Taint::Clean, input_taint == Taint::Clean) {
        return Err(RuntimeEngineError::TaintViolation { step });
    }
    Ok(())
}

pub fn execute_do_without_contract(
    run: &RunFrame,
    step: StepIdx,
    action: ActionId,
    input: SlotIdx,
    seq: SeqNo,
    granted: &CapabilitySet,
    retry_policy: RetryPolicy,
) -> RuntimeEngineResult<RuntimeSignal> {
    let input_taint = match run.read_taint(input) {
        Ok(t) => t,
        Err(CoreError::SlotUninitialized { .. }) => Taint::Clean,
        Err(e) => return Err(RuntimeEngineError::Core(e)),
    };
    if !dispatch_guard::permits(true, input_taint == Taint::Clean) {
        return Err(RuntimeEngineError::TaintViolation { step });
    }

    let required = vb_core::capability::Capability::new("__contract_required__".into(), action);
    let _ = retry_policy;
    let _ = seq;
    Err(RuntimeEngineError::Core(EngineError::CapabilityDenied {
        action,
        required,
        granted: granted.clone(),
    }))
}

pub fn execute_retry_check(
    current_attempt: u16,
    policy: RetryPolicy,
    body: StepIdx,
    exhausted: StepIdx,
) -> StepIdx {
    if dispatch_guard::another(current_attempt, policy.max_attempts) {
        body
    } else {
        exhausted
    }
}

}

#[path = "crates/vb_runtime/src/engine/retry_math.rs"]
mod retry_math {
impl RetryPolicy {
    pub const fn initial_cursor(self) -> Result<RetryCursor, RetryPolicyMathError> {
        if !dispatch_guard::another(0, self.max_attempts) {
            return Err(RetryPolicyMathError::ZeroMaxAttempts);
        }
        Ok(RetryCursor {
            attempt: 1,
            remaining: self.max_attempts,
            delay_ms: 0,
            exhausted: false,
        })
    }

    const fn validate_attempt(self, attempt: u16) -> Result<u16, RetryPolicyMathError> {
        if attempt == 0 {
            return Err(RetryPolicyMathError::ZeroAttempt);
        }
        if dispatch_guard::another(self.max_attempts, attempt) {
            return Err(RetryPolicyMathError::AttemptExceeded);
        }
        Ok(attempt)
    }

}
}
