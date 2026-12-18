use super::{
    ActionTicket, IpcActionOutputPayload, IpcCommand, IpcPayload, IpcResponse, IpcServer, RunId,
    Runtime, SlotIdx, SlotValue, StepIdx, Taint, TestResult, events, open, socket, submit_pending,
    submit_workflow, tick_pending, tick_pending_at, unchanged_after, wire,
};
use std::path::{Path, PathBuf};
use vb_core::{ActionFailureCode, CompiledNodeKind};
use vb_runtime::RuntimeError;
use vb_storage::JournalEvent;
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq, try_assert_ne};

const RUN: RunId = RunId::new(37);
const RETRY: &[u8] = br"version: velvet-ballistics/v1
name: ipc_retry
when: {manual: {}}
steps:
  - id: seed
    set: {output: seed, value: '42'}
  - id: work
    try_again: {max_attempts: 2, delay: '0ms'}
    do: {action: '0', input: '$step.seed'}
  - id: done
    finish: {result: '$step.work'}
";
const REPEAT: &[u8] = br"version: velvet-ballistics/v1
name: ipc_repeat
when: {manual: {}}
steps:
  - id: seed
    set: {output: base, value: '10'}
  - id: r
    repeat:
      max_attempts: 2
      steps:
        - id: act
          do: {action: '0', input: '$base'}
  - id: done
    finish: {result: '$step.r'}
";

struct ResultSocket(IpcServer, PathBuf);

impl ResultSocket {
    fn bind(dir: &Path) -> TestResult<Self> {
        let (server, path) = socket(dir)?;
        Ok(Self(server, path))
    }

    fn assert_response(
        &mut self,
        runtime: &mut Runtime,
        command: IpcCommand,
        bytes: &[u8],
        expected: IpcResponse,
    ) -> TestResult {
        try_assert_eq!(
            wire(&mut self.0, runtime, &self.1, command, 1, bytes)?,
            expected
        )?;
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum ResultKind {
    Complete,
    Fail,
}

impl ResultKind {
    fn command(self) -> IpcCommand {
        match self {
            Self::Complete => IpcCommand::CompleteAction,
            Self::Fail => IpcCommand::FailAction,
        }
    }

    fn bytes(self, ticket: ActionTicket, output_slot: SlotIdx) -> TestResult<Vec<u8>> {
        let payload = match self {
            Self::Complete => IpcPayload::CompleteActionTicket {
                ticket,
                output: output_bytes(output_slot)?,
            },
            Self::Fail => IpcPayload::FailActionTicket {
                ticket,
                error: b"failed".to_vec(),
            },
        };
        Ok(postcard::to_allocvec(&payload)?)
    }
}

fn output_bytes(output_slot: SlotIdx) -> TestResult<Vec<u8>> {
    Ok(postcard::to_allocvec(&IpcActionOutputPayload {
        output_slot,
        value: SlotValue::I64(73),
        taint: Taint::Clean,
    })?)
}

fn legacy_result(kind: ResultKind, first: ActionTicket, slot: SlotIdx) -> TestResult<Vec<u8>> {
    let run_id = first.run;
    let ticket = u64::from(first.step.get());
    let payload = match kind {
        ResultKind::Complete => IpcPayload::CompleteAction {
            run_id,
            ticket,
            output: output_bytes(slot)?,
        },
        ResultKind::Fail => IpcPayload::FailAction {
            run_id,
            ticket,
            error: b"failed".to_vec(),
        },
    };
    Ok(postcard::to_allocvec(&payload)?)
}

#[test]
fn held_completion_cannot_consume_retried_action() -> TestResult {
    delayed_result(ResultKind::Complete)
}

#[test]
fn held_failure_cannot_consume_retried_action() -> TestResult {
    delayed_result(ResultKind::Fail)
}

fn delayed_result(kind: ResultKind) -> TestResult {
    let dir = tempfile::tempdir()?;
    let (journal, mut live) = open(dir.path())?;
    let workflow = vb_compile::compile_workflow(RETRY)?;
    let output = workflow
        .node(StepIdx::new(1))
        .and_then(|node| node.output.slot())
        .ok_or("retry output missing")?;
    submit_workflow(&live, &journal, RUN, workflow)?;
    let first = tick_pending(&mut live, RUN)?;
    let held = kind.bytes(first, output)?;
    let legacy = legacy_result(kind, first, output)?;
    live.fail_action(first, ActionFailureCode::Timeout.into())?;
    let second = tick_pending(&mut live, RUN)?;
    try_assert_eq!((first.attempt, second.attempt), (1, 2))?;
    try_assert_eq!(
        (first.step, first.seq, first.idempotency_key),
        (second.step, second.seq, second.idempotency_key)
    )?;
    let own = kind.bytes(second, output)?;
    drop(live);
    drop(journal);

    let (journal, mut runtime) = open(dir.path())?;
    runtime.recover_and_resume(RUN)?;
    try_assert_eq!(tick_pending(&mut runtime, RUN)?, second)?;
    let prefix = events(&journal, RUN)?;
    let state = runtime.inspect_run_state(RUN)?.clone();
    let pending = runtime.pending_boundary_snapshot(16);
    let mut client = ResultSocket::bind(dir.path())?;
    client.assert_response(&mut runtime, kind.command(), &held, IpcResponse::BadRequest)?;
    client.assert_response(
        &mut runtime,
        kind.command(),
        &legacy,
        IpcResponse::BadRequest,
    )?;
    try_assert_eq!(
        runtime.complete_action(RUN, first.step),
        Err(RuntimeError::InvalidActionCompletion)
    )?;
    runtime.tick_all()?;
    unchanged_after(&runtime, &journal, RUN, &prefix, &state, &pending)?;
    try_assert_eq!(runtime.lookup_pending_action_ticket(RUN, 1), Some(second))?;

    let accepted = IpcResponse::AcceptedRun { run_id: RUN.get() };
    client.assert_response(&mut runtime, kind.command(), &own, accepted)?;
    for _ in 0..8 {
        runtime.tick_all()?;
    }
    let committed = events(&journal, RUN)?;
    let suffix = committed
        .strip_prefix(prefix.as_slice())
        .ok_or("prefix changed")?;
    assert_result_once(kind, second, suffix)?;
    try_assert_eq!(runtime.lookup_pending_action_ticket(RUN, 1), None)?;
    client.assert_response(&mut runtime, kind.command(), &own, IpcResponse::BadRequest)?;
    runtime.tick_all()?;
    try_assert_eq!(events(&journal, RUN)?, committed)?;
    Ok(())
}

fn assert_result_once(
    kind: ResultKind,
    second: ActionTicket,
    suffix: &[JournalEvent],
) -> TestResult {
    let mut completed = Vec::new();
    let mut failed = Vec::new();
    for event in suffix {
        match event {
            JournalEvent::ActionCompletedEnvelope { ticket, value, .. } => {
                completed.push((*ticket, postcard::from_bytes::<SlotValue>(value)?));
            }
            JournalEvent::ActionFailedEvent {
                run,
                step,
                action,
                attempt,
                ..
            } => {
                failed.push((*run, *step, *action, *attempt));
            }
            _ => {}
        }
    }
    match kind {
        ResultKind::Complete => {
            try_assert_eq!(completed.as_slice(), &[(second, SlotValue::I64(73))])?;
            ensure!(failed.is_empty())?;
        }
        ResultKind::Fail => {
            ensure!(completed.is_empty())?;
            try_assert_eq!(
                failed.as_slice(),
                &[(second.run, second.step, second.action, second.attempt)]
            )?;
        }
    }
    Ok(())
}

#[test]
fn step_only_v1_result_bytes_decode_but_never_consume_even_the_first_dispatch() -> TestResult {
    let dir = tempfile::tempdir()?;
    let (journal, mut runtime) = open(dir.path())?;
    submit_pending(&runtime, &journal, RUN)?;
    let first = tick_pending(&mut runtime, RUN)?;
    try_assert_eq!((first.step, first.attempt), (StepIdx::new(1), 1))?;
    let mut client = ResultSocket::bind(dir.path())?;
    let prefix = events(&journal, RUN)?;
    let state = runtime.inspect_run_state(RUN)?.clone();
    let pending = runtime.pending_boundary_snapshot(16);
    let output = output_bytes(SlotIdx::new(1))?;
    let mut complete = vec![6, 37, 1, u8::try_from(output.len())?];
    complete.extend_from_slice(&output);
    for (command, bytes, expected) in [
        (
            IpcCommand::CompleteAction,
            complete,
            IpcPayload::CompleteAction {
                run_id: RUN,
                ticket: 1,
                output,
            },
        ),
        (
            IpcCommand::FailAction,
            vec![7, 37, 1, 1, 42],
            IpcPayload::FailAction {
                run_id: RUN,
                ticket: 1,
                error: vec![42],
            },
        ),
    ] {
        try_assert_eq!(
            postcard::take_from_bytes::<IpcPayload>(&bytes)?,
            (expected, &[][..])
        )?;
        client.assert_response(&mut runtime, command, &bytes, IpcResponse::BadRequest)?;
        runtime.tick_all()?;
        unchanged_after(&runtime, &journal, RUN, &prefix, &state, &pending)?;
    }
    Ok(())
}

#[test]
fn completed_iteration_cannot_redeem_the_next_first_attempt_at_the_same_step() -> TestResult {
    let dir = tempfile::tempdir()?;
    let (journal, mut runtime) = open(dir.path())?;
    let workflow = vb_compile::compile_workflow(REPEAT)?;
    let (step, output) = workflow
        .to_parts()
        .nodes
        .iter()
        .find_map(|node| match node.kind {
            CompiledNodeKind::Do { .. } => Some((node.id, node.output.slot()?)),
            _ => None,
        })
        .ok_or("repeat body has no Do output")?;
    submit_workflow(&runtime, &journal, RUN, workflow)?;
    let first = tick_pending_at(&mut runtime, RUN, step)?;
    let held = ResultKind::Complete.bytes(first, output)?;
    let first_failure = ResultKind::Fail.bytes(first, output)?;
    let legacy = legacy_result(ResultKind::Complete, first, output)?;
    let mut client = ResultSocket::bind(dir.path())?;
    let command = IpcCommand::CompleteAction;
    let accepted = IpcResponse::AcceptedRun { run_id: RUN.get() };
    client.assert_response(&mut runtime, command, &held, accepted.clone())?;
    let next = tick_pending_at(&mut runtime, RUN, step)?;
    try_assert_eq!(
        (next.run_attempt, next.attempt),
        (first.run_attempt, first.attempt)
    )?;
    try_assert_ne!(next, first)?;
    let prefix = events(&journal, RUN)?;
    let state = runtime.inspect_run_state(RUN)?.clone();
    let pending = runtime.pending_boundary_snapshot(16);
    try_assert_eq!(
        runtime.complete_action(RUN, step),
        Err(RuntimeError::InvalidActionCompletion)
    )?;
    client.assert_response(&mut runtime, command, &held, IpcResponse::BadRequest)?;
    client.assert_response(&mut runtime, command, &legacy, IpcResponse::BadRequest)?;
    client.assert_response(
        &mut runtime,
        IpcCommand::FailAction,
        &first_failure,
        IpcResponse::BadRequest,
    )?;
    runtime.tick_all()?;
    unchanged_after(&runtime, &journal, RUN, &prefix, &state, &pending)?;
    let own = ResultKind::Complete.bytes(next, output)?;
    client.assert_response(&mut runtime, command, &own, accepted)?;
    for _ in 0..8 {
        runtime.tick_all()?;
    }
    let committed = events(&journal, RUN)?;
    let suffix = committed
        .strip_prefix(prefix.as_slice())
        .ok_or("iteration prefix changed")?;
    assert_result_once(ResultKind::Complete, next, suffix)?;
    Ok(())
}
