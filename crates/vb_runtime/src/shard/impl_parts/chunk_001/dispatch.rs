impl Shard {
    fn ipc_outcome_key(cmd: &ShardCommand) -> Option<crate::queries::OutcomeKey> {
        use ShardCommand::*;
        let (run, ticket) = match cmd {
            IpcCancel { run } => (*run, u64::MAX),
            IpcActionCompleted { ticket, .. } | IpcActionFailed { ticket, .. } => {
                (ticket.run, ticket.seq.get())
            }
            IpcAskAnswered { answer } => (answer.ticket.run(), answer.ticket.boundary_seq().get()),
            SubmitBoundGateDecision {
                run,
                input,
                operator_trust: vb_core::manual_gate::OperatorTrust::LocalSocketClaim,
            } => (*run, input.gate.get()),
            _ => return None,
        };
        Some(crate::queries::OutcomeKey {
            run,
            ticket: Some(ticket),
        })
    }

    fn dispatch_command(&mut self, cmd: ShardCommand) -> RuntimeResult<bool> {
        let Some(key) = Self::ipc_outcome_key(&cmd) else {
            return self.dispatch_group(cmd);
        };
        let before = self.trace_ring.drop_count();
        let result = self.dispatch_group(cmd);
        let outcome = match &result {
            Ok(_) => self.trace_ring.delivery_result(before),
            Err(_) => crate::queries::CommandOutcome::Unknown,
        };
        self.trace_ring.outcomes.record(key, outcome);
        result
    }

    fn dispatch_group(&mut self, cmd: ShardCommand) -> RuntimeResult<bool> {
        use ShardCommand::*;
        match cmd {
            cmd @ (Submit { .. } | SubmitPrePersisted { .. } | SubmitWithLifetimeCap { .. }) => {
                self.dispatch_basic_submit(cmd)
            }
            cmd @ (SubmitTenantScoped { .. } | SubmitTenantWithInputsAndContracts { .. }) => {
                self.dispatch_tenant_submit(cmd)
            }
            cmd @ (SubmitWithInputs { .. }
            | SubmitWithContracts { .. }
            | SubmitWithInputsAndContracts { .. }) => self.dispatch_input_submit(cmd),
            cmd @ (OpenGate { .. } | SubmitGateDecision { .. } | EscalateGate { .. }) => {
                self.dispatch_legacy_gate(cmd)
            }
            cmd @ (OpenBoundGate { .. }
            | SubmitBoundGateDecision { .. }
            | EscalateBoundGate { .. }) => self.dispatch_bound_gate(cmd),
            cmd @ (ActionCompleted { .. }
            | RegisteredActionCompleted { .. }
            | ActionCompletedLegacy { .. }) => self.dispatch_action_completion(cmd),
            cmd @ (IpcActionCompleted { .. } | IpcActionFailed { .. }) => {
                self.dispatch_ipc_action_delivery(cmd)
            }
            cmd @ (ActionFailed { .. }
            | RuntimeActionFailed { .. }
            | AskAnswered { .. }
            | IpcAskAnswered { .. }) => self.dispatch_resolution(cmd),
            cmd @ (ActivateOwnedSubmission { .. } | Recover { .. } | Resume { .. }) => {
                self.dispatch_activation(cmd)
            }
            cmd @ IpcCancel { .. } => self.dispatch_ipc_delivery(cmd),
            cmd @ (TimerFired { .. } | Cancel { .. } | Kill { .. } | Inspect { .. } | Shutdown) => {
                self.dispatch_lifecycle(cmd)
            }
        }
    }
}

impl Shard {
    fn invalid_command_group() -> RuntimeError {
        RuntimeError::UnsupportedOperation {
            operation: "internal_shard_command_group",
        }
    }
}
