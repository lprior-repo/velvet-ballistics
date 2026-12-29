const CALLS: [&str; 1] = ["value::covers_taint"];

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_003_chunks/chunk_001_preflight_completion.rs"]
mod chunk_001_preflight_completion {

fn validate_completion_output(
    state: &RunState,
    ticket: ActionTicket,
    contract: &ActionContract,
    output: ActionOutputReady,
) -> RuntimeResult<()> {
    let input = do_input_slot(state, ticket)?;
    state
        .store
        .validate_slot_value_taint(output.value, output.taint)
        .map_err(|_| RuntimeError::InvalidActionCompletion)?;
    if output.output_slot != do_output_slot(state, ticket)? {
        return Err(RuntimeError::InvalidActionCompletion);
    }
    reject_taint_downgrade(state, input, contract, output.taint)
}

fn reject_taint_downgrade(
    state: &RunState,
    input: SlotIdx,
    contract: &ActionContract,
    supplied: Taint,
) -> RuntimeResult<()> {
    let input_taint = state
        .frame
        .read_taint(input)
        .map_err(|_| RuntimeError::InvalidActionCompletion)?;
    validate_completion_taint(contract.idempotency, input_taint, supplied)
}

pub(crate) fn validate_completion_taint(
    idempotency: vb_core::action::Idempotency,
    input_taint: Taint,
    supplied: Taint,
) -> RuntimeResult<()> {
    let required = vb_core::action::propagate_action_taint(idempotency, input_taint);
    if covers_taint(required, supplied) {
        Ok(())
    } else {
        Err(RuntimeError::ActionTaintDowngrade { required, supplied })
    }
}
}

// The slot claim must cover every reachable label, not the reverse. Keep the
// traversal pinned too: a repeated handle can arrive with a different label.
#[path = "crates/vb_core/src/value_store.rs"]
mod value_store {
impl ValueStore {
    pub fn validate_slot_value_taint(&self, value: SlotValue, claimed: Taint) -> CoreResult<()> {
        let mut pending = vec![(value, claimed)];
        let mut visited = std::collections::HashSet::new();
        while let Some((current, label)) = pending.pop() {
            validate_label(claimed, label)?;
            match current {
                SlotValue::Null | SlotValue::Bool(_) | SlotValue::I64(_) | SlotValue::F64(_) => {}
                SlotValue::Symbol(id) => {
                    self.symbol(id)?;
                }
                SlotValue::Blob(id) => {
                    self.blob(id)?;
                }
                SlotValue::List(id) => {
                    if visited.insert((0_u8, u64::from(id.get()))) {
                        for (item, taint) in self.list_items_with_taint(id)? {
                            pending.push((item, taint));
                        }
                    }
                }
                SlotValue::Object(id) => {
                    if visited.insert((1_u8, u64::from(id.get()))) {
                        for field in self.object(id)? {
                            pending.push((field.value, field.taint));
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

fn validate_label(claimed: Taint, stored: Taint) -> CoreResult<()> {
    // Each stored label is a minimum the outer claim must cover.
    if covers_taint(stored, claimed) {
        Ok(())
    } else {
        Err(CoreError::InternalInvariantViolation {
            reason: "slot handle taint exceeds claimed taint".into(),
        })
    }
}
}
