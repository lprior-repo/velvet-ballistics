const CALLS: [&str; 7] = ["call_mode::after_restart", "call_mode::after_settled", "call_mode::may_make", "call_mode::completion_fits", ".after_settled", ".may_execute", "RegisteredExecutionMode::after_restart"];

#[path = "crates/vb_runtime/src/shard/types/inspect.rs"]
mod inspect {
impl RegisteredExecutionMode {
    pub(crate) const fn after_restart(a_call_waits: bool) -> Self {
        Self::from_calls(call_mode::after_restart(a_call_waits))
    }

    pub(crate) const fn after_settled(self, tried_again: bool) -> Self {
        Self::from_calls(call_mode::after_settled(self.calls(), tried_again))
    }

    pub(crate) const fn may_execute(self) -> bool {
        call_mode::may_make(self.calls())
    }

    const fn calls(self) -> CallMode {
        match self {
            Self::Live => CallMode::Make,
            Self::ReconcileOnly => CallMode::LookUp,
        }
    }

    const fn from_calls(mode: CallMode) -> Self {
        match mode {
            CallMode::Make => Self::Live,
            CallMode::LookUp => Self::ReconcileOnly,
        }
    }
}
}

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_001/recover_state.rs"]
mod recover_state {

fn execution_mode(boundary: RecoveredRunBoundary) -> RegisteredExecutionMode {
    RegisteredExecutionMode::after_restart(
        boundary.kind() == RecoveredRunBoundaryKind::PendingAction,
    )
}
}

#[path = "crates/vb_runtime/src/runtime/registered_executor.rs"]
mod registered_executor {
impl Runtime {
    pub fn execute_registered_action(
        &mut self,
        adapter: &mut FjallRegister,
        run: RunId,
        wire_step: u64,
        grant: &RegisterGrant,
        presented: ScopedDispatch<'_>,
    ) -> Result<RegisterReceipt, RegisteredExecutionError> {
        let (ticket, context) = self.registered_context(run, wire_step, grant)?;
        self.verify_scoped_execute(presented, &context, ticket, grant)?;
        if !context.mode.may_execute() {
            return Err(ExecutorError::Unauthorized.into());
        }
        // The exclusive runtime borrow keeps the completion route and its free
        // slot stable: neither policy persistence nor the adapter enqueues.
        let remaining = self.shard_for_mut(ticket.run)?.remaining_capacity();
        if !call_mode::completion_fits(remaining) {
            return Err(RuntimeError::QueueFull.into());
        }
        let eval_ctx = AdmissionEvalContext {
            ticket,
            admission_pin: context.admission_pin,
            encoded_bytes: context.encoded_bytes,
            input_taint: context.input_taint,
        };
        self.evaluate_admission_and_persist(eval_ctx)?;
        let receipt = adapter.execute(grant, ticket, context.value)?;
        self.enqueue_registered_completion(ticket, context.output, receipt.clone())?;
        Ok(receipt)
    }
}
}

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_001/completion_helpers.rs"]
mod completion_helpers {
impl Shard {
    fn write_action_completion_frame(
        &mut self,
        run: RunId,
        preflight: ActionCompletionPreflight,
    ) -> RuntimeResult<(SlotIdx, StepIdx, Vec<u8>)> {
        let ActionCompletionPreflight {
            ticket,
            output_slot,
            value,
            taint,
            encoded_value,
            ..
        } = preflight;
        let state = self
            .run_state_get_mut(run)
            .ok_or(RuntimeError::RunNotFound)?;
        state
            .frame
            .write_slot_with_taint(output_slot, value, taint)
            .map_err(|_| RuntimeError::InvalidActionCompletion)?;
        advance_completed_action_frame(state, ticket.step)?;
        state.registered_execution = state.registered_execution.after_settled(false);
        Ok((output_slot, ticket.step, encoded_value))
    }
}
}

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_003_chunks/chunk_002_failure_preflight.rs"]
mod chunk_002_failure_preflight {

pub(crate) fn apply_action_failure_preflight(
    state: &mut RunState,
    preflight: &ActionFailurePreflight,
) -> RuntimeResult<()> {
    let tried_again = preflight.outcome == ActionFailureOutcome::RetryNow;
    state.registered_execution = state.registered_execution.after_settled(tried_again);
    match preflight.outcome {
        ActionFailureOutcome::RetryNow => apply_retry_failure(state, preflight),
        ActionFailureOutcome::DriveHandler => apply_handler_failure(state, preflight),
        ActionFailureOutcome::FailRun => Ok(()),
    }
}
}
