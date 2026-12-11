//! Cold host presence authority. Names only; values are never loaded.
use super::Shard;
use crate::{RuntimeError, RuntimeResult};
use vb_core::CompiledWorkflow;

impl Shard {
    pub(crate) fn validate_secret_submission(
        &self,
        command: &super::ShardCommand,
    ) -> RuntimeResult<()> {
        plain_secret_submission(command).map_or_else(
            || match contract_secret_submission(command) {
                Some((run, workflow, caps, contracts)) => {
                    self.validate_secret_contract_submission(run, workflow, caps, contracts)
                }
                None => Ok(()),
            },
            |(run, workflow, caps)| self.validate_secret_plain_submission(run, workflow, caps),
        )
    }

    fn validate_secret_contract_submission(
        &self,
        run: &vb_core::ids::RunId,
        workflow: &CompiledWorkflow,
        caps: &vb_core::CapabilitySet,
        contracts: &[vb_core::action::ActionContract],
    ) -> RuntimeResult<()> {
        if !workflow_has_secrets(workflow) {
            return Ok(());
        }
        self.validate_submit_admission_with_contracts(*run, workflow, caps.clone(), contracts)
    }

    fn validate_secret_plain_submission(
        &self,
        run: &vb_core::ids::RunId,
        workflow: &CompiledWorkflow,
        caps: &vb_core::CapabilitySet,
    ) -> RuntimeResult<()> {
        if !workflow_has_secrets(workflow) {
            return Ok(());
        }
        self.validate_submit_admission(*run, workflow, caps.clone())
    }
    pub(crate) fn initialize_secret_frame(
        &self,
        workflow: &CompiledWorkflow,
        frame: &mut vb_core::RunFrame,
    ) -> RuntimeResult<()> {
        self.validate_secret_presence(workflow)?;
        if let Some(metadata) = workflow.source_metadata() {
            for binding in metadata.secret_requirements() {
                let Some(slot) = binding.slot() else {
                    continue;
                };
                let expected = vb_core::SlotValue::Symbol(binding.requirement());
                match frame.read_slot(slot) {
                    Ok(value)
                        if *value == expected
                            && frame.read_taint(slot)? == vb_core::Taint::Secret => {}
                    Err(vb_core::CoreError::SlotUninitialized { .. }) => {
                        frame.write_slot_with_taint(slot, expected, vb_core::Taint::Secret)?
                    }
                    _ => {
                        return Err(vb_core::CoreError::InternalInvariantViolation {
                            reason: "secret_input_binding".into(),
                        }
                        .into());
                    }
                }
            }
        }
        Ok(())
    }

    pub(crate) fn prepare_secret_inputs(
        &self,
        workflow: &CompiledWorkflow,
        inputs: &[(vb_core::SlotIdx, vb_core::SlotValue)],
    ) -> RuntimeResult<Vec<(vb_core::SlotIdx, vb_core::SlotValue)>> {
        self.validate_secret_presence(workflow)?;
        let mut filled = Vec::new();
        filled
            .try_reserve_exact(inputs.len())
            .map_err(|_| vb_core::CoreError::AllocationFailed)?;
        filled.extend_from_slice(inputs);
        append_secret_requirements(workflow, &mut filled)?;
        Ok(filled)
    }

    /// Installs host-confirmed requirement names for subsequent admissions.
    pub fn set_available_secret_names(&mut self, names: std::sync::Arc<[Box<str>]>) {
        self.secret_availability = names;
    }

    pub(crate) fn validate_secret_presence(
        &self,
        workflow: &CompiledWorkflow,
    ) -> RuntimeResult<()> {
        if let Some(metadata) = workflow.source_metadata() {
            for binding in metadata.secret_requirements() {
                let name = metadata
                    .symbol(binding.requirement())
                    .ok_or(RuntimeError::SecretUnavailable)?;
                if !self
                    .secret_availability
                    .iter()
                    .any(|available| available.as_ref() == name)
                {
                    return Err(RuntimeError::SecretUnavailable);
                }
            }
        }
        Ok(())
    }
}

type PlainSecretSubmission<'a> = (
    &'a vb_core::ids::RunId,
    &'a CompiledWorkflow,
    &'a vb_core::CapabilitySet,
);

type ContractSecretSubmission<'a> = (
    &'a vb_core::ids::RunId,
    &'a CompiledWorkflow,
    &'a vb_core::CapabilitySet,
    &'a [vb_core::action::ActionContract],
);

fn plain_secret_submission(command: &super::ShardCommand) -> Option<PlainSecretSubmission<'_>> {
    plain_submission_without_cap(command).or_else(|| plain_submission_with_cap(command))
}

fn plain_submission_without_cap(
    command: &super::ShardCommand,
) -> Option<PlainSecretSubmission<'_>> {
    use super::ShardCommand;
    match command {
        ShardCommand::Submit {
            run,
            workflow,
            caps,
        }
        | ShardCommand::SubmitPrePersisted {
            run,
            workflow,
            caps,
        } => Some((run, workflow, caps)),
        _ => None,
    }
}

fn plain_submission_with_cap(command: &super::ShardCommand) -> Option<PlainSecretSubmission<'_>> {
    use super::ShardCommand;
    match command {
        ShardCommand::SubmitWithLifetimeCap {
            run,
            workflow,
            caps,
            ..
        }
        | ShardCommand::SubmitWithInputs {
            run,
            workflow,
            caps,
            ..
        }
        | ShardCommand::SubmitTenantScoped {
            run,
            workflow,
            caps,
            ..
        } => Some((run, workflow, caps)),
        _ => None,
    }
}

fn contract_secret_submission(
    command: &super::ShardCommand,
) -> Option<ContractSecretSubmission<'_>> {
    use super::ShardCommand;
    match command {
        ShardCommand::SubmitWithContracts {
            run,
            workflow,
            caps,
            action_contracts,
        }
        | ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow,
            caps,
            action_contracts,
            ..
        }
        | ShardCommand::SubmitTenantWithInputsAndContracts {
            run,
            workflow,
            caps,
            action_contracts,
            ..
        } => Some((run, workflow, caps, action_contracts)),
        _ => None,
    }
}

fn workflow_has_secrets(workflow: &CompiledWorkflow) -> bool {
    workflow
        .source_metadata()
        .is_some_and(|metadata| !metadata.secret_requirements().is_empty())
}

fn append_secret_requirements(
    workflow: &CompiledWorkflow,
    filled: &mut Vec<(vb_core::SlotIdx, vb_core::SlotValue)>,
) -> RuntimeResult<()> {
    let Some(metadata) = workflow.source_metadata() else {
        return Ok(());
    };
    for binding in metadata.secret_requirements() {
        let Some(slot) = binding.slot() else {
            continue;
        };
        let expected = vb_core::SlotValue::Symbol(binding.requirement());
        if let Some((_, value)) = filled.iter().find(|(candidate, _)| *candidate == slot) {
            if *value != expected {
                return Err(vb_core::CoreError::InternalInvariantViolation {
                    reason: "secret_input_binding".into(),
                }
                .into());
            }
        } else {
            filled
                .try_reserve(1)
                .map_err(|_| vb_core::CoreError::AllocationFailed)?;
            filled.push((slot, expected));
        }
    }
    Ok(())
}
