const CALLS: [&str; 4] = ["operand_policy::remaining", "operand_policy::numeric", "operand_policy::prompt", "operand_policy::selected"];

#[path = "crates/vb_core/src/engine/choose.rs"]
mod choose_pins {
fn choose_expr_target(
    plan: &CompiledWorkflow,
    run: &crate::RunFrame,
    store: &mut ValueStore,
    branches: &[ExprBranch],
    otherwise: Option<StepIdx>,
) -> Result<StepIdx, EngineError> {
    let mut index = 0usize;
    while super::operand_policy::remaining(index, branches.len()) {
        let branch = branches
            .get(index)
            .ok_or(EngineError::InternalInvariantViolation {
                reason: "choose expr branch index checked by loop bound".into(),
            })?;
        if let Some(target) = choose_expr_branch_target(plan, run, store, *branch)? {
            return Ok(target);
        }
        index = index.checked_add(1).ok_or({
            EngineError::InternalInvariantViolation {
                reason: "choose expr branch index overflow".into(),
            }
        })?;
    }

    otherwise.ok_or(EngineError::MissingNextStep { step: run.pc() })
}

fn choose_slot_target(
    run: &crate::RunFrame,
    branches: &[SlotBranch],
    otherwise: Option<StepIdx>,
) -> Result<StepIdx, EngineError> {
    let mut index = 0usize;
    while super::operand_policy::remaining(index, branches.len()) {
        let branch = branches
            .get(index)
            .ok_or(EngineError::InternalInvariantViolation {
                reason: "choose slot branch index checked by loop bound".into(),
            })?;
        if let Some(target) = choose_slot_branch_target(run, *branch)? {
            return Ok(target);
        }
        index = index.checked_add(1).ok_or({
            EngineError::InternalInvariantViolation {
                reason: "choose slot branch index overflow".into(),
            }
        })?;
    }

    otherwise.ok_or(EngineError::MissingNextStep { step: run.pc() })
}

fn choose_expr_branch_target(
    plan: &CompiledWorkflow,
    run: &crate::RunFrame,
    store: &mut ValueStore,
    branch: ExprBranch,
) -> Result<Option<StepIdx>, EngineError> {
    let (value, _taint) =
        super::expr_eval::eval_expr_with_store(plan, run, store, branch.condition)?;
    match value {
        SlotValue::Bool(take) => {
            Ok(super::operand_policy::selected(take, branch.target.get()).map(StepIdx::new))
        }
        other => Err(EngineError::TypeMismatch {
            expected: "boolean",
            found: other.type_name(),
        }),
    }
}

fn choose_slot_branch_target(
    run: &crate::RunFrame,
    branch: SlotBranch,
) -> Result<Option<StepIdx>, EngineError> {
    match run.read_slot(branch.condition)? {
        SlotValue::Bool(take) => {
            Ok(super::operand_policy::selected(*take, branch.target.get()).map(StepIdx::new))
        }
        value => Err(EngineError::TypeMismatch {
            expected: "boolean",
            found: value.type_name(),
        }),
    }
}

}

#[path = "crates/vb_core/src/engine/suspension.rs"]
mod suspension_pins {
pub fn validate_ask_inputs(
    frame: &RunFrame,
    prompt: SlotIdx,
    timeout: Option<SlotIdx>,
) -> CoreResult<()> {
    validate_prompt(*frame.read_slot(prompt)?)?;
    if let Some(timeout) = timeout {
        validate_numeric(*frame.read_slot(timeout)?, "timeout")?;
    }
    Ok(())
}

pub fn validate_numeric(value: SlotValue, expected: &'static str) -> CoreResult<()> {
    if super::operand_policy::numeric(
        matches!(value, SlotValue::I64(_)),
        matches!(value, SlotValue::F64(_)),
    ) {
        Ok(())
    } else {
        Err(EngineError::TypeMismatch {
            expected,
            found: value.type_name(),
        })
    }
}

fn validate_prompt(value: SlotValue) -> CoreResult<()> {
    if super::operand_policy::prompt(matches!(value, SlotValue::Bool(_))) {
        Ok(())
    } else {
        Err(EngineError::TypeMismatch {
            expected: "prompt",
            found: value.type_name(),
        })
    }
}

pub fn validate_suspension_inputs(frame: &RunFrame, kind: &CompiledNodeKind) -> CoreResult<()> {
    match *kind {
        CompiledNodeKind::Ask {
            prompt,
            timeout_slot,
        } => validate_ask_inputs(frame, prompt, timeout_slot.slot()),
        CompiledNodeKind::WaitUntil { deadline_slot } => {
            validate_numeric(*frame.read_slot(deadline_slot)?, "deadline")
        }
        CompiledNodeKind::WaitEvent {
            event,
            timeout_slot,
        } => {
            validate_numeric(*frame.read_slot(event)?, "event")?;
            match timeout_slot.slot() {
                Some(slot) => validate_numeric(*frame.read_slot(slot)?, "timeout"),
                None => Ok(()),
            }
        }
        _ => Ok(()),
    }
}

}

#[path = "crates/vb_runtime/src/primitives/wait_ask/mod.rs"]
mod mod_pins {
pub fn wait_event(
    run: &mut RunFrame,
    event: SlotIdx,
    timeout_slot: Option<SlotIdx>,
) -> Result<vb_core::EngineSignal, EngineError> {
    let event_value = *run.read_slot(event)?;
    validate_numeric(event_value, "event")?;
    if let Some(timeout) = timeout_slot {
        let timeout_value = *run.read_slot(timeout)?;
        validate_numeric(timeout_value, "timeout")?;
    }
    run.increment_executed()?;
    Ok(vb_core::EngineSignal::AwaitingWait)
}

}
