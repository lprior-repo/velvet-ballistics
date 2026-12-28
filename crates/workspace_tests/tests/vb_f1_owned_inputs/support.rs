use velvet_ballistics_workspace_tests::{try_assert_eq, try_assert_ne};

use vb_compile::compile_workflow;
use vb_core::root_bundle::OwnedRootBundle;
use vb_core::value_store::ObjectField;
use vb_core::{
    CompiledWorkflow, InputSlotKind, RunId, RuntimePolicy, SlotIdx, SlotValue, Taint, ValueStore,
    WorkflowDigest,
};
use vb_storage::{
    AcceptedArtifact, OwnedRunInputsRecordV1, RunHeaderRecord, RunSubmission, WorkflowSourceRecord,
};

pub(super) type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
pub(super) const SOURCE: &str = r#"version: velvet-ballistics/v1
name: owned_inputs
when:
  manual: {}
inputs:
  entries: { is: list, of: any, max: 8 }
  flag: { is: boolean }
steps:
  - id: done
    finish:
      result: "$input.entries"
"#;

pub(super) struct Fixture {
    pub(super) workflow: CompiledWorkflow,
    pub(super) artifact: AcceptedArtifact,
    pub(super) source: WorkflowSourceRecord,
    pub(super) bundle: OwnedRootBundle,
    pub(super) run: RunId,
}

pub(super) fn input_slot(wf: &CompiledWorkflow, kind: InputSlotKind) -> TestResult<SlotIdx> {
    wf.input_slots()
        .iter()
        .find(|v| v.kind == kind)
        .map(|v| v.slot)
        .ok_or_else(|| "declared input missing".into())
}

fn arenas(
    wf: &CompiledWorkflow,
    first: i64,
    item: Taint,
) -> TestResult<(ValueStore, vb_core::ListId)> {
    let mut store = ValueStore::with_max_slots(wf.resource_contract().max_slots);
    let key = store.insert_symbol("child")?;
    let blob = store.insert_blob(vec![3u8, 1, 4])?;
    let child = store.insert_list_with_taint(
        Box::from([SlotValue::I64(first), SlotValue::I64(1), SlotValue::I64(7)]),
        Box::from([Taint::Clean, item, Taint::Secret]),
    )?;
    let object = store.insert_object(
        vec![ObjectField::with_taint(
            key,
            SlotValue::List(child),
            Taint::Secret,
        )]
        .into_boxed_slice(),
    )?;
    let middle = store.insert_list(vec![SlotValue::Blob(blob)].into_boxed_slice())?;
    let root = store.insert_list_with_taint(
        Box::from([
            SlotValue::I64(7),
            SlotValue::Object(object),
            SlotValue::List(middle),
            SlotValue::I64(7),
        ]),
        Box::from([
            Taint::Clean,
            Taint::Secret,
            Taint::Clean,
            Taint::DerivedFromSecret,
        ]),
    )?;
    Ok((store, root))
}

pub(super) fn fixture(first: i64, item: Taint, root: Taint) -> TestResult<Fixture> {
    fixture_with_flag(first, item, root, Taint::Clean)
}

pub(super) fn fixture_with_flag(
    first: i64,
    item: Taint,
    root: Taint,
    flag_taint: Taint,
) -> TestResult<Fixture> {
    let workflow = compile_workflow(SOURCE.as_bytes()).map_err(|e| format!("{e:?}"))?;
    let (store, root_id) = arenas(&workflow, first, item)?;
    let entries = input_slot(&workflow, InputSlotKind::List)?;
    let flag = input_slot(&workflow, InputSlotKind::Bool)?;
    let roots = Box::from([
        (flag, SlotValue::Bool(true), flag_taint),
        (entries, SlotValue::List(root_id), root),
    ]);
    let bundle = OwnedRootBundle::new(roots, store.checkpoint_v1(), &workflow)?;
    let artifact =
        vb_storage::admission::prepare_compiled_artifact(&workflow, RuntimePolicy::Strict, &[])?;
    let source = WorkflowSourceRecord {
        digest: WorkflowDigest::from_bytes(blake3::hash(SOURCE.as_bytes()).into()),
        source: SOURCE.as_bytes().to_vec(),
    };
    Ok(Fixture {
        workflow,
        artifact,
        source,
        bundle,
        run: RunId::new(17),
    })
}

pub(super) fn record(f: &Fixture) -> TestResult<OwnedRunInputsRecordV1> {
    Ok(OwnedRunInputsRecordV1::new(
        f.run,
        f.artifact.digest,
        f.source.digest,
        &f.bundle,
        &f.workflow,
    )?)
}

pub(super) fn header(f: &Fixture) -> TestResult<RunHeaderRecord> {
    let accepted_at_ms = u64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis(),
    )?;
    Ok(RunHeaderRecord {
        run: f.run,
        workflow_id: vb_core::WorkflowId::new(0),
        compiled_digest: f.workflow.digest(),
        status: 0,
        accepted_at_ms,
    })
}

pub(super) fn submission(f: &Fixture) -> TestResult<RunSubmission> {
    Ok(RunSubmission::owned(
        f.source.clone(),
        f.artifact.clone(),
        record(f)?,
        header(f)?,
    )?)
}

pub(super) fn issued_artifact(
    journal: &vb_storage::FjallJournal,
    run: RunId,
    prepared: &AcceptedArtifact,
) -> TestResult<AcceptedArtifact> {
    let events = journal.events_for_run_full(run)?;
    let issued_digest = events
        .iter()
        .find_map(|event| match event {
            vb_storage::JournalEvent::RunAdmissionBudget {
                artifact_digest, ..
            } => Some(*artifact_digest),
            _ => None,
        })
        .ok_or("budget receipt missing")?;
    let record = journal
        .compiled_ir(issued_digest)?
        .ok_or("issued artifact missing")?;
    let artifact: AcceptedArtifact = postcard::from_bytes(&record.ir)?;
    try_assert_eq!(artifact.digest, issued_digest)?;
    try_assert_eq!(artifact.accepted_at_seq, vb_storage::EventSeq::new(1))?;
    try_assert_ne!(artifact.digest, prepared.digest)?;
    let mut expected_artifact = prepared.clone();
    expected_artifact.accepted_at_seq = vb_storage::EventSeq::new(1);
    expected_artifact.digest = vb_storage::admission::accepted_artifact_digest(&expected_artifact)?;
    expected_artifact.verification.digest = expected_artifact.digest;
    try_assert_eq!(artifact, expected_artifact)?;
    try_assert_eq!(
        vb_storage::admission::verify_accepted_artifact(&artifact)?.to_parts(),
        vb_storage::admission::verify_accepted_artifact(prepared)?.to_parts()
    )?;
    Ok(artifact)
}
