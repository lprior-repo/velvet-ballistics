enum CommandGroup {
    BasicSubmit,
    TenantSubmit,
    InputSubmit,
    LegacyGate,
    BoundGate,
    ActionCompletion,
    IpcActionDelivery,
    Resolution,
    Activation,
    IpcDelivery,
    Lifecycle,
}

impl Shard {
    fn command_group(cmd: &ShardCommand) -> CommandGroup {
        use {CommandGroup::*, ShardCommand::*};
        match cmd {
            Submit { .. } | SubmitPrePersisted { .. } | SubmitWithLifetimeCap { .. } => BasicSubmit,
            SubmitTenantScoped { .. } | SubmitTenantWithInputsAndContracts { .. } => TenantSubmit,
            SubmitWithInputs { .. }
            | SubmitWithContracts { .. }
            | SubmitWithInputsAndContracts { .. } => InputSubmit,
            OpenGate { .. } | SubmitGateDecision { .. } | EscalateGate { .. } => LegacyGate,
            OpenBoundGate { .. } | SubmitBoundGateDecision { .. } | EscalateBoundGate { .. } => {
                BoundGate
            }
            ActionCompleted { .. }
            | RegisteredActionCompleted { .. }
            | ActionCompletedLegacy { .. } => ActionCompletion,
            IpcActionCompleted { .. } | IpcActionFailed { .. } => IpcActionDelivery,
            ActionFailed { .. }
            | RuntimeActionFailed { .. }
            | AskAnswered { .. }
            | IpcAskAnswered { .. } => Resolution,
            ActivateOwnedSubmission { .. } | Recover { .. } | Resume { .. } => Activation,
            IpcCancel { .. } => IpcDelivery,
            TimerFired { .. } | Cancel { .. } | Kill { .. } | Inspect { .. } | Shutdown => {
                Lifecycle
            }
        }
    }

    fn dispatch_command(&mut self, cmd: ShardCommand) -> RuntimeResult<bool> {
        use CommandGroup::*;
        match Self::command_group(&cmd) {
            BasicSubmit => self.dispatch_basic_submit(cmd),
            TenantSubmit => self.dispatch_tenant_submit(cmd),
            InputSubmit => self.dispatch_input_submit(cmd),
            LegacyGate => self.dispatch_legacy_gate(cmd),
            BoundGate => self.dispatch_bound_gate(cmd),
            ActionCompletion => self.dispatch_action_completion(cmd),
            IpcActionDelivery => self.dispatch_ipc_action_delivery(cmd),
            Resolution => self.dispatch_resolution(cmd),
            Activation => self.dispatch_activation(cmd),
            IpcDelivery => self.dispatch_ipc_delivery(cmd),
            Lifecycle => self.dispatch_lifecycle(cmd),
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
