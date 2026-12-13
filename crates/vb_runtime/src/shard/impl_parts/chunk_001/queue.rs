impl Shard {
    pub fn enqueue(&self, cmd: ShardCommand) -> RuntimeResult<()> {
        if self.control.shutting_down {
            return Err(RuntimeError::ShutdownInProgress);
        }
        if let ShardCommand::ActivateOwnedSubmission {
            run,
            expected_source_digest,
        } = &cmd
        {
            let verified = self.preflight_owned_activation(*run, *expected_source_digest)?;
            return self.enqueue_owned_activation(*run, *expected_source_digest, verified);
        }
        self.prepare_submission_inputs(&cmd)?;
        self.probe_submission_journal(&cmd)?;
        let limit = self.admitted_queue_depth(&cmd)?;
        let duplicate_active = submission_run(&cmd).is_some_and(|run| self.run_state_contains(run));
        let quota = if duplicate_active {
            None
        } else {
            self.pending_submission_quota(&cmd)?
        };
        self.command_queue
            .enqueue_with_reservation(cmd, limit, quota, Some(&self.quota))
    }

    fn prepare_submission_inputs(&self, cmd: &ShardCommand) -> RuntimeResult<()> {
        self.validate_secret_submission(cmd)?;
        match cmd {
            ShardCommand::Submit { workflow, .. }
            | ShardCommand::SubmitWithLifetimeCap { workflow, .. }
            | ShardCommand::SubmitPrePersisted { workflow, .. }
            | ShardCommand::SubmitWithContracts { workflow, .. }
            | ShardCommand::SubmitTenantScoped { workflow, .. } => {
                self.prepare_workflow_inputs(workflow, &[])
            }
            ShardCommand::SubmitWithInputs {
                workflow, inputs, ..
            }
            | ShardCommand::SubmitWithInputsAndContracts {
                workflow, inputs, ..
            }
            | ShardCommand::SubmitTenantWithInputsAndContracts {
                workflow, inputs, ..
            } => self.prepare_workflow_inputs(workflow, inputs),
            ShardCommand::OpenBoundGate {
                gate,
                opened_at_ms,
                requester,
            } => Self::validate_open_bound_gate_submission(gate, *opened_at_ms, requester),
            ShardCommand::EscalateBoundGate { now_ms, .. } => Self::check_not_future(*now_ms),
            _ => Ok(()),
        }
    }

    fn prepare_workflow_inputs(
        &self,
        workflow: &vb_core::workflow::CompiledWorkflow,
        inputs: &[(vb_core::SlotIdx, vb_core::SlotValue)],
    ) -> RuntimeResult<()> {
        let inputs = self.prepare_secret_inputs(workflow, inputs)?;
        crate::shard::helpers::prepare_input_slots(&inputs, workflow)?;
        Ok(())
    }

    fn validate_open_bound_gate_submission(
        gate: &vb_core::manual_gate::BoundManualGate,
        opened_at_ms: u64,
        requester: &vb_core::manual_gate::ApproverId,
    ) -> RuntimeResult<()> {
        crate::shard::lifecycle::validate_bound_open(gate, opened_at_ms, requester)?;
        Self::check_not_future(opened_at_ms)
    }

    fn probe_submission_journal(&self, cmd: &ShardCommand) -> RuntimeResult<()> {
        match cmd {
            ShardCommand::Submit { .. }
            | ShardCommand::SubmitWithLifetimeCap { .. }
            | ShardCommand::ActivateOwnedSubmission { .. }
            | ShardCommand::SubmitPrePersisted { .. }
            | ShardCommand::SubmitWithInputs { .. }
            | ShardCommand::SubmitWithContracts { .. }
            | ShardCommand::SubmitWithInputsAndContracts { .. }
            | ShardCommand::SubmitTenantScoped { .. }
            | ShardCommand::SubmitTenantWithInputsAndContracts { .. } => {
                self.journal.probe()?;
            }
            _ => {}
        }
        Ok(())
    }

    pub(crate) fn enqueue_owned_activation(
        &self,
        run: vb_core::RunId,
        source: vb_core::WorkflowDigest,
        verified: crate::shard::lifecycle::owned_activation::VerifiedOwnedQueueDepth,
    ) -> RuntimeResult<()> {
        if !verified.matches(run, source) {
            return Err(RuntimeError::UnsupportedOperation {
                operation: "owned_activation_queue_authority_mismatch",
            });
        }
        let command = ShardCommand::ActivateOwnedSubmission {
            run,
            expected_source_digest: source,
        };
        let limit = minimum_queue_depth(self.active_run_queue_depth(&command), verified.depth());
        self.command_queue
            .enqueue_with_reservation(command, limit, None, Some(&self.quota))
    }

    fn admitted_queue_depth(&self, cmd: &ShardCommand) -> RuntimeResult<Option<u32>> {
        match cmd {
            ShardCommand::Submit { workflow, .. }
            | ShardCommand::SubmitWithLifetimeCap { workflow, .. }
            | ShardCommand::SubmitPrePersisted { workflow, .. }
            | ShardCommand::SubmitWithInputs { workflow, .. }
            | ShardCommand::SubmitWithContracts { workflow, .. }
            | ShardCommand::SubmitWithInputsAndContracts { workflow, .. }
            | ShardCommand::SubmitTenantScoped { workflow, .. }
            | ShardCommand::SubmitTenantWithInputsAndContracts { workflow, .. } => {
                self.workflow_queue_depth(cmd, workflow)
            }
            ShardCommand::Recover { command } => Ok(minimum_queue_depth(
                self.active_run_queue_depth(cmd),
                command.admitted_queue_depth(),
            )),
            _ => Ok(self.active_run_queue_depth(cmd)),
        }
    }

    fn workflow_queue_depth(
        &self,
        command: &ShardCommand,
        workflow: &vb_core::workflow::CompiledWorkflow,
    ) -> RuntimeResult<Option<u32>> {
        let budget =
            vb_core::budget::AggregateResourceBudget::from_workflow(workflow).map_err(|_| {
                RuntimeError::AdmissionArtifactInvalid {
                    digest: workflow.digest(),
                }
            })?;
        let candidate = budget.max_queue_depth;
        Ok(Some(
            self.active_run_queue_depth(command)
                .map_or(candidate, |admitted| admitted.min(candidate)),
        ))
    }

    fn active_run_queue_depth(&self, command: &ShardCommand) -> Option<u32> {
        command
            .run_id()
            .and_then(|run| self.run_state_get(run))
            .and_then(|state| state.admission.as_ref())
            .and_then(|admission| admission.budget())
            .map(|budget| budget.max_queue_depth)
    }

    #[must_use]
    pub fn command_queue_pending_for(&self, run: RunId) -> u32 {
        self.command_queue.pending_for(run)
    }

    #[must_use]
    pub fn command_queue_len(&self) -> usize {
        self.command_queue.len()
    }

    #[must_use]
    pub fn remaining_capacity(&self) -> usize {
        self.command_queue.remaining_capacity()
    }

    #[must_use]
    pub fn is_queue_full(&self) -> bool {
        self.command_queue.is_full()
    }

    #[must_use]
    pub fn command_queue_capacity(&self) -> usize {
        self.command_queue.capacity()
    }

    #[must_use]
    pub fn active_run_count(&self) -> usize {
        self.runs
            .len()
            .saturating_add(self.run_aggregate.checked_out_len())
    }

    fn run_capacity_error(capacity: usize) -> RuntimeError {
        RuntimeError::ActiveRunCapacityExceeded { capacity }
    }
}

fn minimum_queue_depth(active: Option<u32>, incoming: Option<u32>) -> Option<u32> {
    match (active, incoming) {
        (Some(active), Some(incoming)) => Some(active.min(incoming)),
        (Some(depth), None) | (None, Some(depth)) => Some(depth),
        (None, None) => None,
    }
}

fn submission_run(command: &ShardCommand) -> Option<RunId> {
    match command {
        ShardCommand::Submit { run, .. }
        | ShardCommand::SubmitWithLifetimeCap { run, .. }
        | ShardCommand::SubmitTenantScoped { run, .. }
        | ShardCommand::SubmitTenantWithInputsAndContracts { run, .. }
        | ShardCommand::SubmitPrePersisted { run, .. }
        | ShardCommand::SubmitWithInputs { run, .. }
        | ShardCommand::SubmitWithContracts { run, .. }
        | ShardCommand::SubmitWithInputsAndContracts { run, .. } => Some(*run),
        ShardCommand::Recover { command }
            if matches!(
                &command.admission,
                crate::shard::types::RecoveredAdmissionKind::Historical(admission)
                    if admission.budget().is_some()
            ) =>
        {
            Some(command.run)
        }
        _ => None,
    }
}

include!("queue_migration.rs");
