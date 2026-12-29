#[cfg(test)]
#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;

#[path = "support/ipc_process_crash_recovery.rs"]
mod support;

use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use support::{CrashFixture, TestResult};
use vb_core::{CompiledNodeKind, RunId, SlotIdx, SlotValue, StepIdx, WorkflowDigest};
use vb_ipc::server::IpcResponse;
use vb_ipc::{IpcCommand, IpcPayload, IpcTraceEvent, IpcTraceEventKind};
use vb_storage::{CompiledIrRecord, EventReplayLimit, EventSeq, FjallJournal, JournalEvent};

const MAX_EVENTS: usize = 64;
const MAX_EVIDENCE_BYTES: usize = 1_048_576;
const TRACE_POLLS: u64 = 16;

struct Readback {
    artifact: CompiledIrRecord,
    events: Vec<JournalEvent>,
    raw: Vec<(EventSeq, Vec<u8>)>,
}

fn scalar_ask_workflow() -> TestResult<vb_core::CompiledWorkflow> {
    let mut parts = vb_core::WorkflowParts {
        name: "ipc-process-crash-recovery".into(),
        digest: WorkflowDigest::from_bytes([0; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes: Box::from([
            vb_core::workflow::node(
                StepIdx::new(0),
                CompiledNodeKind::SetConst {
                    value: vb_core::ConstIdx::new(0),
                },
                Some(SlotIdx::new(0)),
                Some(StepIdx::new(1)),
            ),
            vb_core::workflow::node(
                StepIdx::new(1),
                CompiledNodeKind::Ask {
                    prompt: SlotIdx::new(0),
                    timeout_slot: None.into(),
                },
                Some(SlotIdx::new(1)),
                Some(StepIdx::new(2)),
            ),
            vb_core::workflow::node(
                StepIdx::new(2),
                CompiledNodeKind::AskResume {
                    answer: SlotIdx::new(1),
                },
                Some(SlotIdx::new(1)),
                Some(StepIdx::new(3)),
            ),
            vb_core::workflow::node(
                StepIdx::new(3),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(1),
                },
                None,
                None,
            ),
        ]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::from([vb_core::ConstValue::I64(7)]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::new(0),
        step_names: Box::new([]),
        resource_contract: vb_core::ResourceContract::DEFAULT,
        input_slots: Box::new([]),
    };
    parts.digest =
        WorkflowDigest::from_bytes(*blake3::hash(&postcard::to_allocvec(&parts)?).as_bytes());
    Ok(vb_core::CompiledWorkflow::try_from_parts(parts)?)
}

fn wait_workflow(timed_ask: bool) -> TestResult<vb_core::CompiledWorkflow> {
    let mut nodes = vec![vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::SetConst {
            value: vb_core::ConstIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(1)),
    )];
    nodes.push(vb_core::workflow::node(
        StepIdx::new(1),
        if timed_ask {
            CompiledNodeKind::Ask {
                prompt: SlotIdx::new(0),
                timeout_slot: Some(SlotIdx::new(0)).into(),
            }
        } else {
            CompiledNodeKind::WaitUntil {
                deadline_slot: SlotIdx::new(0),
            }
        },
        if timed_ask {
            Some(SlotIdx::new(1))
        } else {
            None
        },
        Some(StepIdx::new(2)),
    ));
    if timed_ask {
        nodes.push(vb_core::workflow::node(
            StepIdx::new(2),
            CompiledNodeKind::AskResume {
                answer: SlotIdx::new(1),
            },
            Some(SlotIdx::new(1)),
            Some(StepIdx::new(3)),
        ));
        nodes.push(vb_core::workflow::node(
            StepIdx::new(3),
            CompiledNodeKind::Finish {
                result: SlotIdx::new(1),
            },
            None,
            None,
        ));
    } else {
        nodes.push(vb_core::workflow::node(
            StepIdx::new(2),
            CompiledNodeKind::Finish {
                result: SlotIdx::new(0),
            },
            None,
            None,
        ));
    }
    let mut parts = vb_core::WorkflowParts {
        name: if timed_ask {
            "ipc-timed-ask"
        } else {
            "ipc-wait"
        }
        .into(),
        digest: WorkflowDigest::from_bytes([0; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes: nodes.into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::from([vb_core::ConstValue::I64(4_000_000_000_000)]),
        slot_count: if timed_ask { 2 } else { 1 },
        symbols_count: 0,
        entry: StepIdx::new(0),
        step_names: Box::new([]),
        resource_contract: vb_core::ResourceContract::DEFAULT,
        input_slots: Box::new([]),
    };
    parts.digest =
        WorkflowDigest::from_bytes(*blake3::hash(&postcard::to_allocvec(&parts)?).as_bytes());
    Ok(vb_core::CompiledWorkflow::try_from_parts(parts)?)
}

fn seed_artifact_with_workflow(
    path: &Path,
    run: RunId,
    workflow: vb_core::CompiledWorkflow,
) -> TestResult<(WorkflowDigest, CompiledIrRecord)> {
    let cache = vb_storage::FjallConfig::try_new(1_048_576).ok_or("invalid seed cache")?;
    let journal = FjallJournal::open(path, Some(cache))?;
    let accepted =
        vb_storage::submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Strict)?;
    let record = journal
        .compiled_ir(accepted.digest)?
        .ok_or("seeded artifact missing")?;
    check_condition!(journal.events_for_run_full(run)?.is_empty());
    check_condition!(journal.run_header(run)?.is_none());
    Ok((workflow.digest(), record))
}

fn seed_artifact(path: &Path, run: RunId) -> TestResult<(WorkflowDigest, CompiledIrRecord)> {
    seed_artifact_with_workflow(path, run, scalar_ask_workflow()?)
}

fn readback(journal: &FjallJournal, run: RunId, digest: WorkflowDigest) -> TestResult<Readback> {
    let limit = EventReplayLimit::new(MAX_EVENTS).ok_or("invalid history bound")?;
    let events = journal.events_for_run_full_bounded(run, limit)?;
    let artifact = journal
        .compiled_ir(digest)?
        .ok_or("retained artifact missing")?;
    check_condition!(journal.run_header(run)?.is_none());
    let mut raw = Vec::new();
    raw.try_reserve(events.len())?;
    let mut captured = artifact.ir.len();
    if captured > MAX_EVIDENCE_BYTES {
        return Err("artifact exceeds evidence bound".into());
    }
    for event in &events {
        let bytes = journal
            .get_event_bytes(run, event.seq())?
            .ok_or("raw journal event missing")?;
        captured = captured
            .checked_add(bytes.len())
            .ok_or("evidence length overflow")?;
        if captured > MAX_EVIDENCE_BYTES {
            return Err("journal exceeds evidence bound".into());
        }
        raw.push((event.seq(), bytes));
    }
    Ok(Readback {
        artifact,
        events,
        raw,
    })
}

fn await_trace(
    fixture: &mut CrashFixture,
    run: RunId,
    correlation: u64,
    matches: impl Fn(&IpcTraceEventKind) -> bool,
) -> TestResult<Vec<IpcTraceEvent>> {
    let payload = postcard::to_allocvec(&IpcPayload::ListEvents {
        run_id: run,
        from_sequence: 0,
    })?;
    for poll in 0..TRACE_POLLS {
        let correlation = correlation
            .checked_add(poll)
            .ok_or("correlation overflow")?;
        let response = fixture.request(IpcCommand::ListEvents, correlation, &payload)?;
        let IpcResponse::Events { events } = response else {
            return Err("ListEvents did not return events".into());
        };
        check_condition!(events.len() <= MAX_EVENTS);
        if events.iter().any(|event| matches(&event.kind)) {
            return Ok(events);
        }
    }
    Err("trace boundary did not appear within bounded requests".into())
}

fn scheduled_ask(events: &[JournalEvent], run: RunId) -> TestResult<(EventSeq, StepIdx, u16)> {
    check_assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, JournalEvent::AskScheduledEvent { .. }))
            .count(),
        1
    );
    let (event_run, seq, step, attempt) = events
        .iter()
        .find_map(|event| match event {
            JournalEvent::AskScheduledEvent {
                run,
                seq,
                step,
                attempt,
            } => Some((*run, *seq, *step, *attempt)),
            _ => None,
        })
        .ok_or("durable Ask scheduling event missing")?;
    check_assert_eq!(event_run, run);
    check_assert_eq!(step, StepIdx::new(1));
    check_assert_eq!(attempt, 1);
    Ok((seq, step, attempt))
}

fn assert_single_submission_and_prefix_steps(events: &[JournalEvent]) {
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, JournalEvent::RunAccepted { .. }))
            .count(),
        1
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, JournalEvent::RunAdmissionBudget { .. }))
            .count(),
        1
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, JournalEvent::RunAdmission { .. }))
            .count(),
        0
    );
    for original_step in [StepIdx::new(0), StepIdx::new(1)] {
        assert_eq!(
            events
                .iter()
                .filter(|event| matches!(
                    event,
                    JournalEvent::StepStarted { step, .. } if *step == original_step
                ))
                .count(),
            1
        );
    }
}

fn assert_no_failed_outcomes(events: &[JournalEvent]) {
    assert!(!events.iter().any(|event| matches!(
        event,
        JournalEvent::RunFailedEvent { .. }
            | JournalEvent::RunCancelled { .. }
            | JournalEvent::RunKilled { .. }
            | JournalEvent::AskTimedOutEvent { .. }
            | JournalEvent::StepFailed { .. }
            | JournalEvent::ActionFailedEvent { .. }
            | JournalEvent::ActionAbandoned { .. }
    )));
}

fn assert_prompt_value(events: &[JournalEvent]) -> TestResult {
    let last_write = events
        .iter()
        .rev()
        .find_map(|event| match event {
            JournalEvent::SlotWrittenEvent { slot, value, .. } if *slot == SlotIdx::new(0) => {
                Some(value)
            }
            _ => None,
        })
        .ok_or("prompt slot has no write")?;
    let bytes = last_write
        .as_deref()
        .ok_or("prompt slot value was not captured")?;
    check_assert_eq!(bytes, postcard::to_allocvec(&SlotValue::I64(7))?.as_slice());
    check_assert_eq!(postcard::from_bytes::<SlotValue>(bytes)?, SlotValue::I64(7));
    Ok(())
}

fn assert_completed_result(
    events: &[JournalEvent],
    run: RunId,
    schedule: (EventSeq, StepIdx, u16),
) -> TestResult {
    check_assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, JournalEvent::AskAnsweredEvent { .. }))
            .count(),
        1
    );
    check_condition!(events.iter().any(|event| matches!(
        event,
        JournalEvent::AskAnsweredEvent { run: id, seq, step, attempt }
            if *id == run && *seq > schedule.0
                && *step == schedule.1 && *attempt == schedule.2
    )));
    check_assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, JournalEvent::RunFinished { .. }))
            .count(),
        1
    );
    let (finish_index, result) = events
        .iter()
        .enumerate()
        .find_map(|(index, event)| match event {
            JournalEvent::RunFinished {
                run: id,
                result,
                attempt,
                ..
            } if *id == run && *attempt == schedule.2 => Some((index, *result)),
            _ => None,
        })
        .ok_or("matching terminal event missing")?;
    check_assert_eq!(result, SlotIdx::new(1));
    let last_write = events
        .get(..finish_index)
        .ok_or("terminal position missing")?
        .iter()
        .rev()
        .find_map(|event| match event {
            JournalEvent::SlotWrittenEvent { slot, value, .. } if *slot == result => Some(value),
            _ => None,
        })
        .ok_or("result slot has no pre-terminal write")?;
    let bytes = last_write
        .as_deref()
        .ok_or("terminal result was not captured")?;
    check_assert_eq!(
        bytes,
        postcard::to_allocvec(&SlotValue::I64(77))?.as_slice()
    );
    check_assert_eq!(
        postcard::from_bytes::<SlotValue>(bytes)?,
        SlotValue::I64(77)
    );
    Ok(())
}

#[test]
fn real_ipc_process_recovers_untimed_ask_after_sigkill() -> TestResult {
    let mut fixture = CrashFixture::new()?;
    let run = RunId::new(86_069);
    let (workflow, original_artifact) = seed_artifact(fixture.db_path(), run)?;
    fixture.start_server("first.sock")?;
    let payload = postcard::to_allocvec(&IpcPayload::SubmitRun(vb_ipc::SubmitRunPayload {
        run_id: run,
        workflow,
        input: Vec::new(),
    }))?;
    check_assert_eq!(
        fixture.request(IpcCommand::SubmitRun, 100, &payload)?,
        IpcResponse::AcceptedRun { run_id: run.get() }
    );
    let trace = await_trace(&mut fixture, run, 200, |kind| {
        matches!(kind, IpcTraceEventKind::StepStarted { run: id, step }
            if *id == run && *step == StepIdx::new(1))
    })?;
    check_condition!(!trace.iter().any(|event| matches!(
        &event.kind,
        IpcTraceEventKind::RunFinished { .. }
            | IpcTraceEventKind::RunFailed { .. }
            | IpcTraceEventKind::RunCancelled { .. }
    )));
    let query = postcard::to_allocvec(&IpcPayload::InspectPendingAsk { run_id: run })?;
    let IpcResponse::PendingAsk {
        run_id: found,
        ask_step,
        boundary_seq,
        ..
    } = fixture.request(IpcCommand::InspectPendingAsk, 250, &query)?
    else {
        return Err("socket did not report the pending Ask before the crash".into());
    };
    check_assert_eq!(found, run.get());
    check_assert_eq!(ask_step, StepIdx::new(1));
    let killed = fixture.kill_and_reap()?;
    check_assert_eq!(killed.signal(), Some(9));
    fixture.copy_after_exit()?;

    fixture.start_server("second.sock")?;
    let answer = postcard::to_allocvec(&IpcPayload::AnswerAskBound {
        run_id: run,
        ticket: u64::from(ask_step.get()),
        boundary_seq,
        answer: postcard::to_allocvec(&SlotValue::I64(77))?,
        taint: Some(vb_core::Taint::Clean),
    })?;
    check_assert_eq!(
        fixture.request(IpcCommand::AnswerAsk, 300, &answer)?,
        IpcResponse::AcceptedRun { run_id: run.get() }
    );
    await_trace(
        &mut fixture,
        run,
        400,
        |kind| matches!(kind, IpcTraceEventKind::RunFinished { run: id } if *id == run),
    )?;
    check_assert_eq!(
        fixture.request(IpcCommand::Shutdown, 500, &[])?,
        IpcResponse::ShuttingDown
    );
    check_condition!(fixture.wait_for_exit()?.success());

    let crashed =
        fixture.inspect_copy(|journal| readback(journal, run, original_artifact.digest))?;
    check_assert_eq!(crashed.artifact, original_artifact);
    assert_single_submission_and_prefix_steps(&crashed.events);
    assert_no_failed_outcomes(&crashed.events);
    assert_prompt_value(&crashed.events)?;
    check_assert_eq!(
        crashed
            .events
            .iter()
            .filter(|event| matches!(event, JournalEvent::StepStarted { .. }))
            .count(),
        2
    );
    check_condition!(matches!(
        crashed.events.first(),
        Some(JournalEvent::RunAccepted { run: id, workflow: digest, .. })
            if *id == run && *digest == workflow
    ));
    check_condition!(crashed.events.iter().any(|event| matches!(
        event,
        JournalEvent::RunAdmissionBudget { artifact_digest, policy, .. }
            if *artifact_digest == original_artifact.digest
                && *policy == vb_core::RuntimePolicy::Strict
    )));
    let schedule = scheduled_ask(&crashed.events, run)?;
    check_assert_eq!((boundary_seq, ask_step), (schedule.0.get(), schedule.1));
    check_condition!(!crashed.events.iter().any(|event| matches!(
        event,
        JournalEvent::AskAnsweredEvent { .. }
            | JournalEvent::AskTimedOutEvent { .. }
            | JournalEvent::RunFinished { .. }
            | JournalEvent::RunFailedEvent { .. }
            | JournalEvent::RunCancelled { .. }
            | JournalEvent::RunKilled { .. }
    )));
    fixture.delete_copy()?;
    fixture.copy_after_exit()?;
    let completed =
        fixture.inspect_copy(|journal| readback(journal, run, original_artifact.digest))?;
    check_assert_eq!(completed.artifact, original_artifact);
    assert_single_submission_and_prefix_steps(&completed.events);
    assert_no_failed_outcomes(&completed.events);
    assert_prompt_value(&completed.events)?;
    check_condition!(completed.events.starts_with(&crashed.events));
    check_condition!(completed.raw.starts_with(&crashed.raw));
    check_assert_eq!(scheduled_ask(&completed.events, run)?, schedule);
    assert_completed_result(&completed.events, run, schedule)?;
    fixture.delete_copy()?;
    fixture.finish()
}

fn submit_and_crash_at_step(
    fixture: &mut CrashFixture,
    run: RunId,
    workflow: WorkflowDigest,
    step: StepIdx,
) -> TestResult {
    fixture.start_server("first.sock")?;
    let payload = postcard::to_allocvec(&IpcPayload::SubmitRun(vb_ipc::SubmitRunPayload {
        run_id: run,
        workflow,
        input: Vec::new(),
    }))?;
    check_assert_eq!(
        fixture.request(IpcCommand::SubmitRun, 100, &payload)?,
        IpcResponse::AcceptedRun { run_id: run.get() }
    );
    await_trace(&mut *fixture, run, 200, |kind| {
        matches!(kind, IpcTraceEventKind::StepStarted { run: id, step: started }
            if *id == run && *started == step)
    })?;
    let killed = fixture.kill_and_reap()?;
    check_assert_eq!(killed.signal(), Some(9));
    fixture.copy_after_exit()?;
    Ok(())
}

fn shutdown_second_server(fixture: &mut CrashFixture, run: RunId) -> TestResult {
    check_assert_eq!(
        fixture.request(IpcCommand::Shutdown, 500, &[])?,
        IpcResponse::ShuttingDown
    );
    check_condition!(fixture.wait_for_exit()?.success());
    let _ = run;
    Ok(())
}

fn assert_prefix_history(crashed: &Readback, completed: &Readback) -> TestResult {
    check_condition!(completed.events.starts_with(&crashed.events));
    check_condition!(completed.raw.starts_with(&crashed.raw));
    Ok(())
}

#[test]
fn real_ipc_process_recovers_suspended_wait_after_sigkill() -> TestResult {
    let mut fixture = CrashFixture::new()?;
    let run = RunId::new(86_071);
    let (workflow, original_artifact) =
        seed_artifact_with_workflow(fixture.db_path(), run, wait_workflow(false)?)?;
    submit_and_crash_at_step(&mut fixture, run, workflow, StepIdx::new(1))?;
    fixture.start_server("second.sock")?;
    let query = postcard::to_allocvec(&IpcPayload::InspectRun { run_id: run })?;
    check_assert_eq!(
        fixture.request(IpcCommand::InspectRun, 250, &query)?,
        IpcResponse::Inspected { run_id: run.get() }
    );
    shutdown_second_server(&mut fixture, run)?;
    let crashed =
        fixture.inspect_copy(|journal| readback(journal, run, original_artifact.digest))?;
    check_assert_eq!(
        crashed
            .events
            .iter()
            .filter(|event| matches!(event, JournalEvent::WaitScheduledEvent { step, attempt, .. } if *step == StepIdx::new(1) && *attempt == 1))
            .count(),
        1
    );
    check_assert_eq!(
        crashed
            .events
            .iter()
            .filter(|event| matches!(event, JournalEvent::SuspensionDeadlineEvent { step, attempt, .. } if *step == StepIdx::new(1) && *attempt == 1))
            .count(),
        1
    );
    check_condition!(!crashed.events.iter().any(|event| matches!(
        event,
        JournalEvent::WaitResolvedEvent { .. }
            | JournalEvent::RunFinished { .. }
            | JournalEvent::RunFailedEvent { .. }
            | JournalEvent::RunCancelled { .. }
            | JournalEvent::RunKilled { .. }
    )));
    fixture.delete_copy()?;
    fixture.copy_after_exit()?;
    let completed =
        fixture.inspect_copy(|journal| readback(journal, run, original_artifact.digest))?;
    assert_prefix_history(&crashed, &completed)?;
    check_assert_eq!(completed.events, crashed.events);
    fixture.delete_copy()?;
    fixture.finish()
}

#[test]
fn real_ipc_process_recovers_timed_ask_after_sigkill() -> TestResult {
    let mut fixture = CrashFixture::new()?;
    let run = RunId::new(86_072);
    let (workflow, original_artifact) =
        seed_artifact_with_workflow(fixture.db_path(), run, wait_workflow(true)?)?;
    submit_and_crash_at_step(&mut fixture, run, workflow, StepIdx::new(1))?;
    fixture.start_server("second.sock")?;
    let query = postcard::to_allocvec(&IpcPayload::InspectPendingAsk { run_id: run })?;
    let IpcResponse::PendingAsk {
        run_id: found,
        ask_step,
        boundary_seq,
        ..
    } = fixture.request(IpcCommand::InspectPendingAsk, 250, &query)?
    else {
        return Err("restarted socket did not report the timed pending ask".into());
    };
    check_assert_eq!((found, ask_step), (run.get(), StepIdx::new(1)));
    let answer = postcard::to_allocvec(&IpcPayload::AnswerAskBound {
        run_id: run,
        ticket: u64::from(ask_step.get()),
        boundary_seq,
        answer: postcard::to_allocvec(&SlotValue::I64(77))?,
        taint: Some(vb_core::Taint::Clean),
    })?;
    check_assert_eq!(
        fixture.request(IpcCommand::AnswerAsk, 300, &answer)?,
        IpcResponse::AcceptedRun { run_id: run.get() }
    );
    await_trace(
        &mut fixture,
        run,
        400,
        |kind| matches!(kind, IpcTraceEventKind::RunFinished { run: id } if *id == run),
    )?;
    shutdown_second_server(&mut fixture, run)?;
    let crashed =
        fixture.inspect_copy(|journal| readback(journal, run, original_artifact.digest))?;
    check_assert_eq!(
        crashed
            .events
            .iter()
            .filter(|event| matches!(event, JournalEvent::SuspensionDeadlineEvent { step, .. } if *step == StepIdx::new(1)))
            .count(),
        1
    );
    check_condition!(!crashed.events.iter().any(|event| matches!(
        event,
        JournalEvent::AskAnsweredEvent { .. }
            | JournalEvent::AskTimedOutEvent { .. }
            | JournalEvent::RunFinished { .. }
    )));
    fixture.delete_copy()?;
    fixture.copy_after_exit()?;
    let completed =
        fixture.inspect_copy(|journal| readback(journal, run, original_artifact.digest))?;
    assert_prefix_history(&crashed, &completed)?;
    check_assert_eq!(
        completed
            .events
            .iter()
            .filter(|event| matches!(event, JournalEvent::AskAnsweredEvent { .. }))
            .count(),
        1
    );
    check_assert_eq!(
        completed
            .events
            .iter()
            .filter(|event| matches!(event, JournalEvent::RunFinished { .. }))
            .count(),
        1
    );
    fixture.delete_copy()?;
    fixture.finish()
}

#[path = "support/answered_restart.rs"]
mod answered_restart;
