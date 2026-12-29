use super::{
    DurabilityMode, PreparedSubmission, TypedInputs, generate_submit_run_id, submission_header,
    submission_policy,
};
use vb_core::{
    CompiledWorkflow, SlotIdx, Taint,
    root_bundle::{OwnedRootBundle, OwnedRootBundleError},
};
use vb_storage::admission::prepare_compiled_artifact;
use vb_storage::{
    AcceptedArtifact, JournalError, OwnedInputError, RunHeaderRecord, RunSubmission,
    WorkflowSourceRecord,
};

pub(super) fn prepare_records(
    source: Vec<u8>,
    compiled: &CompiledWorkflow,
    inputs: TypedInputs,
    durability: DurabilityMode,
) -> Result<PreparedSubmission, JournalError> {
    let artifact = prepare_compiled_artifact(compiled, submission_policy(durability), &[])?;
    let run = vb_core::RunId::new(generate_submit_run_id());
    let source_record = source_record(source);
    let header = submission_header(run, compiled.digest())?;
    let admission = retain_inputs(compiled, inputs, source_record, artifact, header)?;
    Ok(PreparedSubmission {
        admission,
        run,
        digest: compiled.digest(),
        step_count: compiled.node_count(),
    })
}

fn source_record(source: Vec<u8>) -> WorkflowSourceRecord {
    let digest = vb_core::WorkflowDigest::from_bytes(blake3::hash(&source).into());
    WorkflowSourceRecord { digest, source }
}

fn retain_inputs(
    compiled: &CompiledWorkflow,
    inputs: TypedInputs,
    source: WorkflowSourceRecord,
    artifact: AcceptedArtifact,
    header: RunHeaderRecord,
) -> Result<RunSubmission, JournalError> {
    if has_cold_default(compiled) {
        let bundle = owned_bundle(compiled, &inputs)?;
        let retained = vb_storage::OwnedRunInputsRecordV1::new(
            header.run,
            artifact.digest,
            source.digest,
            &bundle,
            compiled,
        )?;
        return RunSubmission::owned(source, artifact, retained, header);
    }
    let retained = vb_storage::RunInputsRecord::new(
        header.run,
        artifact.digest,
        source.digest,
        compiled,
        inputs,
    )?;
    RunSubmission::new(source, artifact, retained, header)
}

fn has_cold_default(compiled: &CompiledWorkflow) -> bool {
    compiled
        .input_slots()
        .iter()
        .any(|slot| slot.constraint.default_cold.is_some())
}

fn owned_bundle(
    compiled: &CompiledWorkflow,
    inputs: &[(SlotIdx, vb_core::SlotValue)],
) -> Result<OwnedRootBundle, OwnedInputError> {
    let mut store =
        vb_core::value_store::ValueStore::with_max_slots(compiled.resource_contract().max_slots);
    if let Some(metadata) = compiled.source_metadata() {
        vb_core::workflow::source_metadata::seed_source_symbols(metadata, &mut store)
            .map_err(|error| OwnedInputError::Bundle(OwnedRootBundleError::Checkpoint(error)))?;
    }
    let roots = inputs
        .iter()
        .map(|&(slot, value)| (slot, value, input_taint(compiled, slot)))
        .collect::<Vec<_>>()
        .into_boxed_slice();
    OwnedRootBundle::new(roots, store.checkpoint_v1(), compiled).map_err(OwnedInputError::Bundle)
}

fn input_taint(compiled: &CompiledWorkflow, slot: SlotIdx) -> Taint {
    if compiled
        .input_slots()
        .iter()
        .any(|input| input.slot == slot && input.constraint.secretness.is_secret())
    {
        Taint::Secret
    } else {
        Taint::Clean
    }
}
