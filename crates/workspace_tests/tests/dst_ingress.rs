#![forbid(unsafe_code)]

use std::{num::NonZeroUsize, path::Path, sync::Arc};

use bytes::Bytes;
use vb_core::{CompiledWorkflow, RunId, RuntimePolicy, SlotValue, Taint, WorkflowDigest};
use vb_ipc::{
    IPC_HEADER_LEN, IpcCommand, IpcError, IpcFrameHeader, IpcPayload, MaxPayloadBytes,
    SubmitRunPayload, decode_frame, encode_frame, encode_payload,
    server::{
        IpcResponse, WorkflowResolutionError, WorkflowResolver,
        dispatch::dispatch_command_with_resolver,
    },
};
use vb_runtime::{
    RuntimeError, journal::RuntimeJournalConfig, recovery::RuntimeRecoveryProduct,
    runtime::Runtime, shard::ShardConfig,
};
use vb_storage::{
    DurabilityProfile, EventSeq, FjallJournal, JournalEvent, JournalWriterQueue, RunInputsRecord,
    StorageLimits,
    admission::submit_artifact,
    recovery::complete_scalar::replay_scalar_success_with_inputs,
    slot_extra::{DecodedSlotWrittenExtra, decode_slot_written_extra},
};
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(731);
const EVENTS: usize = 10;

#[path = "dst_ingress/durable.rs"]
mod durable;
const CORRELATION: u64 = 0x1234_abcd_9876_5678;
const SOURCE: &[u8] = br"version: velvet-ballistics/v1
name: dst_ingress
when: {manual: {}}
inputs: {base: {is: number}}
steps:
  - id: answer
    set: {output: answer, value: '$input.base + 1'}
  - id: done
    finish: {result: '$step.answer'}
";

struct Resolver<'a> {
    workflow: &'a CompiledWorkflow,
    calls: Vec<WorkflowDigest>,
}

impl WorkflowResolver for Resolver<'_> {
    fn resolve_workflow(
        &mut self,
        digest: WorkflowDigest,
    ) -> Result<CompiledWorkflow, WorkflowResolutionError> {
        self.calls.push(digest);
        if digest != self.workflow.digest() {
            return Err(WorkflowResolutionError::NotFound);
        }
        Ok(self.workflow.clone())
    }
}

struct Node {
    runtime: Runtime,
    journal: Arc<FjallJournal>,
    queue: Arc<JournalWriterQueue>,
}

impl Node {
    fn open(path: &Path) -> TestResult<Self> {
        Self::open_with(path, DurabilityProfile::Journaled, 16)
    }

    fn open_with(
        path: &Path,
        profile: DurabilityProfile,
        step_budget_per_tick: u64,
    ) -> TestResult<Self> {
        Self::open_bounded(path, profile, step_budget_per_tick, 128, 64)
    }

    fn open_bounded(
        path: &Path,
        profile: DurabilityProfile,
        step_budget_per_tick: u64,
        capacity: usize,
        batch: usize,
    ) -> TestResult<Self> {
        let journal = Arc::new(FjallJournal::open(path, None)?);
        let queue = Arc::new(JournalWriterQueue::new(
            capacity,
            batch,
            StorageLimits::DEFAULT,
        )?);
        let shared = RuntimeJournalConfig::new(profile)
            .shared_journal(Arc::clone(&journal), Arc::clone(&queue))?;
        let config = ShardConfig {
            policy: RuntimePolicy::Strict,
            step_budget_per_tick,
            ..ShardConfig::default()
        };
        let runtime = Runtime::new(NonZeroUsize::MIN, config, shared)?;
        Ok(Self {
            runtime,
            journal,
            queue,
        })
    }

    fn dispatch(&mut self, wire: &[u8], resolver: &mut Resolver<'_>) -> TestResult<IpcResponse> {
        let (header, payload) = wire.split_at_checked(IPC_HEADER_LEN).ok_or("short frame")?;
        let frame = decode_frame(
            header.try_into()?,
            Bytes::copy_from_slice(payload),
            MaxPayloadBytes::DEFAULT,
        )?;
        let expected = IpcFrameHeader::new(
            IpcCommand::SubmitRun,
            0,
            CORRELATION,
            u32::try_from(payload.len())?,
        );
        try_assert_eq!(frame.header(), expected)?;
        try_assert_eq!(frame.payload().bytes().as_ref(), payload)?;
        Ok(dispatch_command_with_resolver(
            &frame.header(),
            frame.payload().bytes(),
            &mut self.runtime,
            Some(resolver),
        ))
    }

    fn empty_storage(&self) -> TestResult {
        try_assert_eq!(
            self.journal.events_for_run_full(RUN)?,
            Vec::<JournalEvent>::new()
        )?;
        try_assert_eq!(self.journal.get_event_bytes(RUN, EventSeq::ZERO)?, None)?;
        try_assert_eq!(self.journal.run_inputs(RUN)?, None)?;
        Ok(())
    }

    fn idle(&self) -> TestResult {
        let counters = self.runtime.counters_snapshot();
        try_assert_eq!(
            (
                counters.runs_submitted,
                counters.runs_completed,
                counters.runs_failed,
                counters.steps_executed
            ),
            (0, 0, 0, 0)
        )?;
        try_assert_eq!(self.runtime.list_active_runs(1, None).len(), 0)?;
        self.check_queue(0)
    }

    fn check_queue(&self, count: usize) -> TestResult {
        self.check_queue_after(count, 0)
    }

    fn check_queue_after(&self, count: usize, stable: usize) -> TestResult {
        self.check_shared_queue(count, 0, stable)
    }

    /// `count` rows of `RUN` and `other` rows of other runs wait in the queue.
    fn check_shared_queue(&self, count: usize, other: usize, stable: usize) -> TestResult {
        let counts = self.queue.pending_profile_counts()?;
        let queued = count.checked_add(other).ok_or("queue count overflow")?;
        try_assert_eq!((counts.journaled, counts.strict), (queued, 0))?;
        let high = if count == 0 {
            None
        } else {
            Some(EventSeq::new(u64::try_from(
                stable
                    .checked_add(count)
                    .and_then(|n| n.checked_sub(1))
                    .ok_or("invalid frontier")?,
            )?))
        };
        try_assert_eq!(self.queue.pending_high_water_for_run(RUN)?, high)?;
        Ok(())
    }

    fn complete(&mut self) -> TestResult {
        for _ in 0..8 {
            self.runtime.tick_all()?;
            if self.runtime.counters_snapshot().runs_completed == 1 {
                break;
            }
        }
        let counters = self.runtime.counters_snapshot();
        try_assert_eq!(
            (
                counters.runs_submitted,
                counters.runs_completed,
                counters.runs_failed
            ),
            (1, 1, 0)
        )?;
        try_assert_eq!(self.runtime.list_active_runs(1, None).len(), 0)?;
        self.empty_storage()?;
        self.check_queue(EVENTS)
    }

    fn flush(&self, expected: usize) -> TestResult {
        let report = self.queue.flush_batch_durable(&self.journal)?;
        try_assert_eq!((report.drained, report.written), (expected, expected))?;
        self.check_queue(0)
    }
}

fn wire(payload: &IpcPayload) -> TestResult<Vec<u8>> {
    let body = encode_payload(payload, MaxPayloadBytes::DEFAULT)?;
    Ok(encode_frame(
        IpcCommand::SubmitRun,
        0,
        CORRELATION,
        body.bytes(),
    )?)
}

fn reject_invalid(
    node: &mut Node,
    resolver: &mut Resolver<'_>,
    submit: SubmitRunPayload,
) -> TestResult {
    let mismatch = wire(&IpcPayload::SubmitRunInline(submit))?;
    let (_, short) = mismatch.split_last().ok_or("empty frame")?;
    let error = node
        .dispatch(short, resolver)
        .err()
        .ok_or("accepted truncated frame")?;
    try_assert_eq!(
        error.downcast_ref::<IpcError>(),
        Some(&IpcError::PayloadLengthMismatch {
            header: mismatch
                .len()
                .checked_sub(IPC_HEADER_LEN)
                .ok_or("missing header")?,
            actual: short
                .len()
                .checked_sub(IPC_HEADER_LEN)
                .ok_or("missing header")?,
        })
    )?;
    try_assert_eq!(resolver.calls.len(), 0)?;
    node.runtime.tick_all()?;
    node.idle()?;
    node.flush(0)?;
    node.empty_storage()?;
    try_assert_eq!(
        node.dispatch(&mismatch, resolver)?,
        IpcResponse::CommandPayloadMismatch
    )?;
    try_assert_eq!(resolver.calls.len(), 0)?;
    node.runtime.tick_all()?;
    node.idle()?;
    node.flush(0)?;
    node.empty_storage()
}

fn check_result(events: &[JournalEvent]) -> TestResult {
    let Some((
        JournalEvent::RunFinished {
            result, attempt: 1, ..
        },
        prefix,
    )) = events.split_last()
    else {
        return Err(format!("missing final first-attempt finish {events:?}").into());
    };
    let mut writes = prefix.iter().filter_map(|event| match event {
        JournalEvent::SlotWrittenEvent {
            slot, value, extra, ..
        } if slot == result => Some((value, extra)),
        _ => None,
    });
    let (value, extra) = writes.next().ok_or("result slot was never written")?;
    try_assert_eq!(writes.count(), 0)?;
    try_assert_eq!(
        value.as_deref(),
        Some(postcard::to_allocvec(&SlotValue::I64(42))?.as_slice())
    )?;
    let extra = decode_slot_written_extra(extra.as_deref().ok_or("missing result taint")?)
        .map_err(|error| format!("invalid result taint {error:?}"))?;
    let DecodedSlotWrittenExtra::Envelope(envelope) = extra else {
        return Err("unexpected legacy result taint".into());
    };
    try_assert_eq!(envelope.taint, Taint::Clean)?;
    Ok(())
}

fn snapshot(journal: &FjallJournal, inputs: &RunInputsRecord) -> TestResult<Vec<Vec<u8>>> {
    try_assert_eq!(journal.run_inputs(RUN)?.as_ref(), Some(inputs))?;
    let events = journal.events_for_run_full(RUN)?;
    try_assert_eq!(events.len(), EVENTS)?;
    let [
        JournalEvent::RunAccepted { workflow, .. },
        admission @ JournalEvent::RunAdmissionBudget {
            policy: RuntimePolicy::Strict,
            ..
        },
        JournalEvent::CompatibilityDecisionEvent { .. },
        JournalEvent::RunBudgetOriginEvent { .. },
        JournalEvent::StepStarted { step: set, .. },
        JournalEvent::SlotWrittenEvent { .. },
        JournalEvent::StepSucceeded { step: set_done, .. },
        JournalEvent::StepStarted { step: finish, .. },
        JournalEvent::StepSucceeded {
            step: finish_done, ..
        },
        JournalEvent::RunFinished { .. },
    ] = events.as_slice()
    else {
        return Err(format!("unexpected durable event order {events:?}").into());
    };
    try_assert_eq!(*workflow, inputs.workflow_digest())?;
    inputs.validate_admission(admission)?;
    try_assert_eq!(
        (set.get(), set_done.get(), finish.get(), finish_done.get()),
        (0, 0, 1, 1)
    )?;
    check_result(&events)?;
    let mut rows = Vec::with_capacity(EVENTS);
    for (index, event) in events.iter().enumerate() {
        let seq = EventSeq::new(u64::try_from(index)?);
        try_assert_eq!((event.run_id(), event.seq()), (RUN, seq))?;
        let row = journal
            .get_event_bytes(RUN, seq)?
            .ok_or("missing event bytes")?;
        try_assert_eq!(&vb_storage::journal::parse_event(&row)?, event)?;
        rows.push(row);
    }
    try_assert_eq!(
        journal.get_event_bytes(RUN, EventSeq::new(u64::try_from(EVENTS)?))?,
        None
    )?;
    Ok(rows)
}

fn submission(
    node: &Node,
    workflow: &CompiledWorkflow,
) -> TestResult<(
    RunInputsRecord,
    SubmitRunPayload,
    vb_storage::AcceptedArtifact,
)> {
    let artifact = submit_artifact(&node.journal, workflow, RuntimePolicy::Strict)?;
    let [input] = workflow.input_slots() else {
        return Err("expected one input".into());
    };
    let expected = RunInputsRecord::new(
        RUN,
        artifact.digest,
        workflow.digest(),
        workflow,
        Box::new([(input.slot, SlotValue::I64(41))]),
    )?;
    let submit = SubmitRunPayload {
        run_id: RUN,
        workflow: workflow.digest(),
        input: postcard::to_allocvec([SlotValue::I64(41)].as_slice())?,
    };
    Ok((expected, submit, artifact))
}

fn check_input_replay(
    rows: &[JournalEvent],
    workflow: &CompiledWorkflow,
    retained: &RunInputsRecord,
) -> TestResult {
    let [(slot, value)] = retained.inputs() else {
        return Err("expected one retained scalar input".into());
    };
    let replay =
        |value, taint| replay_scalar_success_with_inputs(rows, workflow, &[(*slot, value, taint)]);
    let frame = replay(*value, Taint::Clean)?
        .ok_or("missing scalar replay for a successful input step")?
        .into_frame();
    try_assert_eq!((frame.pc().get(), frame.executed()), (1, 1))?;
    try_assert_eq!(frame.read_slot(*slot)?, &SlotValue::I64(41))?;
    let [
        ..,
        JournalEvent::SlotWrittenEvent { slot: answer, .. },
        JournalEvent::StepSucceeded { .. },
    ] = rows
    else {
        return Err("missing the first step's durable answer".into());
    };
    try_assert_eq!(frame.read_slot(*answer)?, &SlotValue::I64(42))?;
    try_assert_eq!(frame.read_taint(*answer)?, Taint::Clean)?;
    ensure!(replay(SlotValue::I64(40), Taint::Clean).is_err())?;
    ensure!(replay(*value, Taint::Secret).is_err())?;
    Ok(())
}

#[test]
fn ipc_replays_success_after_input_cut() -> TestResult {
    let dir = tempfile::tempdir()?;
    let workflow = vb_compile::compile_workflow(SOURCE)?;
    let mut node = Node::open_with(dir.path(), DurabilityProfile::Strict, 1)?;
    let (expected, submit, _) = submission(&node, &workflow)?;
    let request = wire(&IpcPayload::SubmitRun(submit))?;
    let mut resolver = Resolver {
        workflow: &workflow,
        calls: Vec::new(),
    };
    try_assert_eq!(
        node.dispatch(&request, &mut resolver)?,
        IpcResponse::AcceptedRun { run_id: RUN.get() }
    )?;
    node.runtime.tick_all()?;
    let live = node.runtime.inspect_run_state(RUN)?;
    try_assert_eq!((live.frame.pc().get(), live.frame.executed()), (1, 1))?;
    let rows = node.journal.events_for_run_full(RUN)?;
    try_assert_eq!(rows.len(), 7)?;
    let Some(JournalEvent::StepSucceeded { step, .. }) = rows.last() else {
        return Err(format!("expected first-step success, got {rows:?}").into());
    };
    try_assert_eq!(step.get(), 0)?;
    drop(node);

    let mut reopened = Node::open_with(dir.path(), DurabilityProfile::Strict, 1)?;
    let retained = reopened
        .journal
        .run_inputs(RUN)?
        .ok_or("missing retained input")?;
    try_assert_eq!(&retained, &expected)?;
    let durable = reopened.journal.events_for_run_full(RUN)?;
    try_assert_eq!(&durable, &rows)?;
    check_input_replay(&durable, &workflow, &retained)?;
    reopened.runtime.recover_and_resume(RUN)?;
    try_assert_eq!(&reopened.journal.events_for_run_full(RUN)?, &rows)?;

    reopened.runtime.tick_all()?;
    try_assert_eq!(reopened.runtime.counters_snapshot().runs_completed, 1)?;
    ensure!(
        reopened
            .journal
            .events_for_run_full(RUN)?
            .starts_with(&rows)
    )?;
    let durable = snapshot(&reopened.journal, &expected)?;
    reopened.runtime.tick_all()?;
    try_assert_eq!(snapshot(&reopened.journal, &expected)?, durable)?;
    Ok(())
}

#[test]
fn ipc_submission_survives_queued_restart() -> TestResult {
    let dir = tempfile::tempdir()?;
    let workflow = vb_compile::compile_workflow(SOURCE)?;
    let mut node = Node::open(dir.path())?;
    let (expected, submit, _) = submission(&node, &workflow)?;
    let request = wire(&IpcPayload::SubmitRun(submit.clone()))?;
    let mut resolver = Resolver {
        workflow: &workflow,
        calls: Vec::new(),
    };
    reject_invalid(&mut node, &mut resolver, submit)?;
    for execute in [false, true] {
        try_assert_eq!(
            node.dispatch(&request, &mut resolver)?,
            IpcResponse::AcceptedRun { run_id: RUN.get() }
        )?;
        try_assert_eq!(node.runtime.counters_snapshot().runs_submitted, 1)?;
        try_assert_eq!(node.runtime.counters_snapshot().steps_executed, 0)?;
        node.check_queue(4)?;
        node.empty_storage()?;
        if execute {
            node.complete()?;
        }
        drop(node);
        node = Node::open(dir.path())?;
        node.idle()?;
        node.empty_storage()?;
    }
    try_assert_eq!(
        node.dispatch(&request, &mut resolver)?,
        IpcResponse::AcceptedRun { run_id: RUN.get() }
    )?;
    try_assert_eq!(resolver.calls, vec![workflow.digest(); 3])?;
    node.complete()?;
    node.flush(EVENTS)?;
    let durable = snapshot(&node.journal, &expected)?;
    drop(node);

    let mut reopened = Node::open(dir.path())?;
    reopened.idle()?;
    try_assert_eq!(snapshot(&reopened.journal, &expected)?, durable)?;
    match reopened.runtime.recover_product(RUN)? {
        RuntimeRecoveryProduct::CannotResume(product) => {
            try_assert_eq!(product.reason(), "terminal_state")?
        }
        other => return Err(format!("unexpected terminal recovery {other:?}").into()),
    }
    try_assert_eq!(
        reopened.runtime.recover_and_resume(RUN),
        Err(RuntimeError::RecoveryCannotResume {
            reason: "terminal_state".into()
        })
    )?;
    reopened.runtime.tick_all()?;
    reopened.idle()?;
    reopened.flush(0)?;
    try_assert_eq!(snapshot(&reopened.journal, &expected)?, durable)?;
    Ok(())
}
