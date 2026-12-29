#![forbid(unsafe_code)]

use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use vb_core::action::ActionOutputReady;
use vb_core::root_bundle::OwnedRootBundle;
use vb_core::{
    ActionId, CompiledNodeKind, RunId, RuntimePolicy, SlotIdx, SlotValue, StepIdx, Taint,
    ValueStore, WorkflowDigest,
    action::{ActionContract, ActionName, Idempotency, RetrySafety, SideEffect},
};
use vb_runtime::journal::StorageRuntimeJournal;
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::ShardConfig;
use vb_storage::{
    FjallJournal, OwnedRunInputsRecordV1, RunHeaderRecord, RunSubmission, WorkflowSourceRecord,
};

use super::super::support::TestResult;

pub(super) const RUN: RunId = RunId::new(4_713_031);

pub(super) struct OwnedCase {
    pub(super) directory: tempfile::TempDir,
    pub(super) workflow: vb_core::CompiledWorkflow,
    pub(super) source_digest: WorkflowDigest,
    pub(super) run: RunId,
}

impl OwnedCase {
    pub(super) fn new_from_source(run: RunId, source: &str) -> TestResult<Self> {
        Self::new_at(run, source, now_ms()?)
    }

    pub(super) fn new_at(run: RunId, source: &str, accepted_at_ms: u64) -> TestResult<Self> {
        let workflow = vb_compile::compile_workflow(source.as_bytes())?;
        vb_validate::shared::validate(&workflow.to_parts())?;
        let source_digest = WorkflowDigest::from_bytes(blake3::hash(source.as_bytes()).into());
        let input = workflow
            .input_slots()
            .first()
            .ok_or("input slot missing")?
            .slot;
        let store = ValueStore::with_max_slots(workflow.resource_contract().max_slots);
        let bundle = OwnedRootBundle::new(
            Box::from([(input, SlotValue::I64(41), Taint::Clean)]),
            store.checkpoint_v1(),
            &workflow,
        )?;
        let artifact = vb_storage::admission::prepare_compiled_artifact(
            &workflow,
            RuntimePolicy::Strict,
            &[contract()?],
        )?;
        let inputs =
            OwnedRunInputsRecordV1::new(run, artifact.digest, source_digest, &bundle, &workflow)?;
        let submission = RunSubmission::owned(
            WorkflowSourceRecord {
                digest: source_digest,
                source: source.as_bytes().to_vec(),
            },
            artifact,
            inputs,
            RunHeaderRecord {
                run,
                workflow_id: vb_core::WorkflowId::new(0),
                compiled_digest: workflow.digest(),
                status: 0,
                accepted_at_ms,
            },
        )?;
        let directory = tempfile::tempdir()?;
        let journal = FjallJournal::open(directory.path(), None)?;
        journal.commit_run_submission(&submission, RuntimePolicy::Strict)?;
        Ok(Self {
            directory,
            workflow,
            source_digest,
            run,
        })
    }

    pub(super) fn open(&self) -> TestResult<(Arc<FjallJournal>, Runtime)> {
        let journal = Arc::new(FjallJournal::open(self.directory.path(), None)?);
        let runtime = Runtime::new(
            NonZeroUsize::MIN,
            ShardConfig {
                policy: RuntimePolicy::Strict,
                step_budget_per_tick: 1,
                ..ShardConfig::default()
            },
            StorageRuntimeJournal::shared_strict(journal.clone()),
        )?;
        Ok((journal, runtime))
    }

    pub(super) fn activate(&self) -> TestResult<(Arc<FjallJournal>, Runtime)> {
        let (journal, runtime) = self.open()?;
        runtime.activate_owned_submission(self.run, self.source_digest)?;
        Ok((journal, runtime))
    }
}

pub(super) fn now_ms() -> TestResult<u64> {
    Ok(u64::try_from(
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis(),
    )?)
}

fn contract() -> TestResult<ActionContract> {
    Ok(ActionContract {
        id: ActionId::new(0),
        name: ActionName::new("nested-retry-handler")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5_000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    })
}

pub(super) fn action_step(case: &OwnedCase) -> TestResult<StepIdx> {
    case.workflow
        .to_parts()
        .nodes
        .iter()
        .find(|node| matches!(node.kind, CompiledNodeKind::Do { .. }))
        .map(|node| node.id)
        .ok_or_else(|| "nested action step missing".into())
}

pub(super) fn action_output(case: &OwnedCase) -> TestResult<SlotIdx> {
    case.workflow
        .to_parts()
        .nodes
        .iter()
        .find(|node| matches!(node.kind, CompiledNodeKind::Do { .. }))
        .and_then(|node| node.output.slot())
        .ok_or_else(|| "nested action output missing".into())
}

pub(super) fn pending_action(
    runtime: &mut Runtime,
    journal: &FjallJournal,
    case: &OwnedCase,
    step: StepIdx,
    bound: usize,
) -> TestResult<vb_core::ActionTicket> {
    for _ in 0..bound {
        runtime.tick_all()?;
        if let Some(ticket) = runtime.lookup_pending_action_ticket(case.run, u64::from(step.get()))
        {
            return Ok(ticket);
        }
    }
    Err(format!(
        "bounded drive did not expose the nested action ticket: failed={}, trace={:?}, state={:?}, events={:?}, nodes={:?}",
        runtime.counters_snapshot().runs_failed,
        runtime.list_events(case.run)?,
        runtime.inspect_run_state(case.run).ok().map(|state| (state.frame.pc(), state.frame.executed())),
        journal.events_for_run_full(case.run)?,
        case.workflow.to_parts().nodes
    ).into())
}

pub(super) fn output_for(slot: SlotIdx, value: i64) -> TestResult<ActionOutputReady> {
    let encoded = postcard::to_allocvec(&SlotValue::I64(value))?;
    Ok(ActionOutputReady {
        output_slot: slot,
        value: SlotValue::I64(value),
        taint: Taint::Clean,
        encoded_len: u32::try_from(encoded.len())?,
    })
}
