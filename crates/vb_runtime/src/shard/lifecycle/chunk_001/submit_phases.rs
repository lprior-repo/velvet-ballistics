use super::*;
use crate::admission::RunAdmission;
use crate::shard::helpers;
use vb_core::{RunFrame, WorkflowDigest};

mod persistence {
    include!("submit_persistence.rs");
}

struct Submission<'a> {
    run: RunId,
    workflow: CompiledWorkflow,
    contracts: &'a [ActionContract],
    options: SubmitOptions,
}

struct PreparedInputs {
    values: Vec<(SlotIdx, SlotValue)>,
    store: ValueStore,
}

struct Header {
    run: RunId,
    digest: WorkflowDigest,
    artifact: WorkflowDigest,
    started_millis: u64,
    admission: Option<RunAdmission>,
}

impl Shard {
    pub(super) fn handle_submit_with_inputs_contracts_and_header_mode(
        &mut self,
        run: RunId,
        workflow: CompiledWorkflow,
        inputs: &[(SlotIdx, SlotValue)],
        caps: CapabilitySet,
        contracts: &[ActionContract],
        options: SubmitOptions,
    ) -> RuntimeResult<()> {
        let submission = Submission {
            run,
            workflow,
            contracts,
            options,
        };
        submission.admit(self, inputs, caps)?;
        if let Err(error) = self.drive_run(run) {
            release_unowned_submission_after_drive_failure(self, run)?;
            return Err(error);
        }
        Ok(())
    }

    pub(crate) fn admit_compiled_submission(
        &mut self,
        run: RunId,
        workflow: CompiledWorkflow,
        inputs: &[(SlotIdx, SlotValue)],
        caps: CapabilitySet,
        contracts: &[ActionContract],
    ) -> RuntimeResult<()> {
        self.preflight_owner_submission(run)?;
        if contracts.is_empty() && caps.is_empty() {
            self.validate_submit_admission(run, &workflow, caps.clone())?;
        } else {
            self.validate_submit_admission_with_contracts(run, &workflow, caps.clone(), contracts)?;
        }
        let submission = Submission {
            run,
            workflow,
            contracts,
            options: SubmitOptions::persist(None),
        };
        self.journal.probe().map_err(admission_backpressure)?;
        submission
            .admit(self, inputs, caps)
            .map_err(admission_backpressure)
    }

    fn preflight_owner_submission(&self, run: RunId) -> RuntimeResult<()> {
        self.command_queue.require_unfenced()?;
        if self.control.shutting_down {
            return Err(RuntimeError::ShutdownInProgress);
        }
        if self.terminal_runs_contains(run) || self.run_state_contains(run) {
            return Err(RuntimeError::RunAlreadyExists);
        }
        if let Some(journal) = self.journal.storage_journal()
            && (journal.run_header(run)?.is_some()
                || journal
                    .get_event_bytes(run, vb_storage::EventSeq::ZERO)?
                    .is_some())
        {
            return Err(RuntimeError::RunAlreadyExists);
        }
        validate_capacity(self, run)?;
        if !self.command_queue.is_empty() {
            return Err(RuntimeError::QueueFull);
        }
        Ok(())
    }
}

fn admission_backpressure(error: RuntimeError) -> RuntimeError {
    match &error {
        RuntimeError::StorageJournalAppend { source }
        | RuntimeError::AdmissionHeaderPersistenceFailed { source }
            if matches!(
                &**source,
                vb_storage::JournalError::QueueFull
                    | vb_storage::JournalError::JournalBatchBytesExceeded { .. }
            ) =>
        {
            RuntimeError::QueueFull
        }
        _ => error,
    }
}

impl Submission<'_> {
    fn admit(
        self,
        shard: &mut Shard,
        inputs: &[(SlotIdx, SlotValue)],
        caps: CapabilitySet,
    ) -> RuntimeResult<()> {
        validate_capacity(shard, self.run)?;
        let inputs = self.prepare_inputs(shard, inputs)?;
        let header = self.header(shard, &inputs.values, caps)?;
        let frame = self.prepare_frame(shard, &inputs.values, &header)?;
        let (frame, bytes) = header.persist(
            shard,
            &self.workflow,
            inputs.values,
            frame,
            self.options.persist_header,
        )?;
        let run = self.run;
        let state = self.into_state(frame, inputs.store, header, bytes);
        publish_admission(shard, run, state)
    }

    fn prepare_inputs(
        &self,
        shard: &Shard,
        inputs: &[(SlotIdx, SlotValue)],
    ) -> RuntimeResult<PreparedInputs> {
        let mut store = ValueStore::with_max_slots(self.workflow.resource_contract().max_slots);
        shard.validate_secret_presence(&self.workflow)?;
        let secrets = shard.prepare_secret_inputs(&self.workflow, inputs)?;
        let values = helpers::prepare_input_slots(&secrets, &self.workflow)?;
        if let Some(metadata) = self.workflow.source_metadata() {
            vb_core::workflow::source_metadata::seed_source_symbols(metadata, &mut store)?;
        }
        Ok(PreparedInputs { values, store })
    }

    fn header(
        &self,
        shard: &Shard,
        inputs: &[(SlotIdx, SlotValue)],
        caps: CapabilitySet,
    ) -> RuntimeResult<Header> {
        let digest = self.workflow.digest();
        let input_digest =
            vb_storage::inputs::compute_input_digest(inputs).map_err(RuntimeError::from)?;
        let started_millis = crate::shard::helpers::submission_time()?;
        let artifact = shard.admission_artifact(&self.workflow, self.contracts)?;
        let admission = self.bind_inputs(shard, artifact, caps, input_digest)?;
        Ok(Header {
            run: self.run,
            digest,
            artifact,
            started_millis,
            admission,
        })
    }

    fn bind_inputs(
        &self,
        shard: &Shard,
        artifact: WorkflowDigest,
        caps: CapabilitySet,
        input_digest: WorkflowDigest,
    ) -> RuntimeResult<Option<RunAdmission>> {
        let admission = shard.build_admission_with_budget(
            self.run,
            &self.workflow,
            artifact,
            caps,
            self.options.lifetime_cap,
        )?;
        Ok(admission.map(|admission| {
            let bound =
                admission.with_input_digest(vb_storage::RunInputBinding::Digest(input_digest));
            match self.options.tenant {
                Some(tenant) => bound.with_tenant(tenant),
                None => bound,
            }
        }))
    }

    fn prepare_frame(
        &self,
        shard: &mut Shard,
        inputs: &[(SlotIdx, SlotValue)],
        header: &Header,
    ) -> RuntimeResult<RunFrame> {
        execution_binding::validate(
            shard.artifact_store.as_ref(),
            shard.policy,
            header.artifact,
            &self.workflow,
            self.contracts,
        )?;
        let run = self.run;
        shard.prepare_run_slots(run)?;
        let mut frame = shard.take_frame_for(run, &self.workflow)?;
        if let Err(error) = helpers::seed_input_slots(&mut frame, inputs, &self.workflow) {
            shard.release_frame(frame);
            return Err(error);
        }
        if let Err(error) = shard.reserve_run_budget(run, header.admission.as_ref(), &self.workflow)
        {
            shard.release_frame(frame);
            return Err(error);
        }
        Ok(frame)
    }

    fn into_state(
        self,
        frame: RunFrame,
        store: ValueStore,
        header: Header,
        journal_bytes_written: u64,
    ) -> RunState {
        let action_attempts = helpers::new_action_attempts(frame.step_count());
        RunState {
            registered_execution: crate::shard::types::RegisteredExecutionMode::Live,
            frame,
            run_attempt: core::num::NonZeroU16::MIN,
            workflow: self.workflow,
            store,
            action_attempts,
            admission: header.admission,
            run_started_millis: Some(header.started_millis),
            collect_states: CollectStates::new(),
            journal_bytes_written,
            action_contracts: self.contracts.to_vec().into_boxed_slice(),
        }
    }
}

fn validate_capacity(shard: &Shard, run: RunId) -> RuntimeResult<()> {
    if shard.run_state_contains(run) {
        return Err(RuntimeError::RunAlreadyExists);
    }
    if !crate::shard::run_table::has_room(shard.active_run_count(), shard.max_active_runs) {
        return Err(RuntimeError::ActiveRunCapacityExceeded {
            capacity: shard.max_active_runs,
        });
    }
    Ok(())
}

fn publish_admission(shard: &mut Shard, run: RunId, state: RunState) -> RuntimeResult<()> {
    shard.terminal_runs_remove(run);
    if let Err(error) = shard.admit_run_state(run, state, RuntimeState::Initial) {
        if let Some(state) = shard.run_state_remove(run) {
            shard.release_frame(state.frame);
        }
        shard.release_admission_quota(run)?;
        shard.discard_journal_sequence(run);
        return Err(error);
    }
    shard.trace_ring.push(TraceEvent::RunSubmitted { run });
    shard.counters.inc_submitted();
    Ok(())
}

fn release_unowned_submission_after_drive_failure(
    shard: &mut Shard,
    run: RunId,
) -> RuntimeResult<()> {
    if shard.run_state_contains(run)
        || shard.checked_out_run_contains(run)
        || shard.runtime_state_get(run).is_some()
    {
        return Ok(());
    }
    shard.release_admission_quota(run)?;
    shard.discard_journal_sequence(run);
    Ok(())
}

#[cfg(test)]
mod drive_failure_accounting_tests {
    include!("submit_phases_tests.rs");
}
