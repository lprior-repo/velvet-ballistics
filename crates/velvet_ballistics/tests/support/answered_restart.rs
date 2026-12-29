use super::*;
use vb_core::workflow::{LifecycleState, node};
use velvet_ballistics::lifecycle::run_is_over;

// The second Ask reads the first answer. Finish must still return the first
// answer after the second one has written a different value following restart.
fn two_questions() -> TestResult<vb_core::CompiledWorkflow> {
    let mut parts = scalar_ask_workflow()?.to_parts();
    let mut nodes = parts.nodes.into_vec();
    let _finish = nodes.pop().ok_or("missing Finish")?;
    let first = SlotIdx::new(1);
    let second = SlotIdx::new(2);
    nodes.extend([
        node(
            StepIdx::new(3),
            CompiledNodeKind::Ask {
                prompt: first,
                timeout_slot: None.into(),
            },
            Some(second),
            Some(StepIdx::new(4)),
        ),
        node(
            StepIdx::new(4),
            CompiledNodeKind::AskResume { answer: second },
            Some(second),
            Some(StepIdx::new(5)),
        ),
        node(
            StepIdx::new(5),
            CompiledNodeKind::Finish { result: first },
            None,
            None,
        ),
    ]);
    parts.nodes = nodes.into_boxed_slice();
    parts.slot_count = 3;
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    parts.digest =
        WorkflowDigest::from_bytes(*blake3::hash(&postcard::to_allocvec(&parts)?).as_bytes());
    Ok(vb_core::CompiledWorkflow::try_from_parts(parts)?)
}

fn pending(f: &mut CrashFixture, run: RunId, id: u64, step: u16, slot: u16) -> TestResult<u64> {
    let query = postcard::to_allocvec(&IpcPayload::InspectPendingAsk { run_id: run })?;
    let IpcResponse::PendingAsk {
        run_id,
        ask_step,
        answer_slot,
        boundary_seq,
    } = f.request(IpcCommand::InspectPendingAsk, id, &query)?
    else {
        return Err("lost pending Ask".into());
    };
    check_assert_eq!(
        (run_id, ask_step, answer_slot),
        (run.get(), StepIdx::new(step), SlotIdx::new(slot))
    );
    Ok(boundary_seq)
}

fn answer(
    f: &mut CrashFixture,
    run: RunId,
    id: u64,
    step: u64,
    boundary_seq: u64,
    n: i64,
) -> TestResult {
    let payload = postcard::to_allocvec(&IpcPayload::AnswerAskBound {
        run_id: run,
        ticket: step,
        boundary_seq,
        answer: postcard::to_allocvec(&SlotValue::I64(n))?,
        taint: Some(vb_core::Taint::Clean),
    })?;
    check_assert_eq!(
        f.request(IpcCommand::AnswerAsk, id, &payload)?,
        IpcResponse::AcceptedRun { run_id: run.get() }
    );
    Ok(())
}

#[test]
fn sigkill_after_answer_restores_next_ask_not_a_completed_run() -> TestResult {
    let mut f = CrashFixture::new()?;
    let run = RunId::new(86084);
    let (workflow, artifact) = seed_artifact_with_workflow(f.db_path(), run, two_questions()?)?;
    f.start_server("first.sock")?;
    let payload = postcard::to_allocvec(&IpcPayload::SubmitRun(vb_ipc::SubmitRunPayload {
        run_id: run,
        workflow,
        input: vec![],
    }))?;
    check_assert_eq!(
        f.request(IpcCommand::SubmitRun, 100, &payload)?,
        IpcResponse::AcceptedRun { run_id: run.get() }
    );
    let started = |kind: &IpcTraceEventKind, wanted| matches!(kind,IpcTraceEventKind::StepStarted{run:id,step} if *id==run && *step==StepIdx::new(wanted));
    await_trace(&mut f, run, 120, |kind| started(kind, 1))?;
    let first = pending(&mut f, run, 150, 1, 1)?;
    answer(&mut f, run, 160, 1, first, 77)?;
    await_trace(&mut f, run, 200, |kind| started(kind, 3))?;
    let second = pending(&mut f, run, 250, 3, 2)?;
    check_condition!(second > first);
    check_assert_eq!(f.kill_and_reap()?.signal(), Some(9));
    f.copy_after_exit()?;
    f.start_server("second.sock")?;
    check_assert_eq!(pending(&mut f, run, 280, 3, 2)?, second);
    answer(&mut f, run, 300, 3, second, 99)?;
    await_trace(
        &mut f,
        run,
        400,
        |kind| matches!(kind,IpcTraceEventKind::RunFinished{run:id} if *id==run),
    )?;
    shutdown_second_server(&mut f, run)?;
    let crashed = f.inspect_copy(|db| readback(db, run, artifact.digest))?;
    f.delete_copy()?;
    f.copy_after_exit()?;
    let done = f.inspect_copy(|db| readback(db, run, artifact.digest))?;
    assert_prefix_history(&crashed, &done)?;
    assert_no_failed_outcomes(&done.events);
    check_assert_eq!(crashed.artifact, artifact);
    check_assert_eq!(done.artifact, artifact);
    check_condition!(!run_is_over(&crashed.events));
    check_assert_eq!(
        vb_storage::derive_lifecycle_state_from_events(&crashed.events),
        LifecycleState::WaitingAnswer
    );
    check_assert_eq!(
        vb_storage::derive_lifecycle_state_from_events(&done.events),
        LifecycleState::Completed
    );
    check_condition!(run_is_over(&done.events));
    for (rows, answers) in [(&crashed.events, vec![1]), (&done.events, vec![1, 3])] {
        let scheduled: Vec<_> = rows
            .iter()
            .filter_map(|e| match e {
                JournalEvent::AskScheduledEvent { step, seq, .. } => Some((step.get(), seq.get())),
                _ => None,
            })
            .collect();
        check_assert_eq!(scheduled, vec![(1, first), (3, second)]);
        let actual: Vec<_> = rows
            .iter()
            .filter_map(|e| match e {
                JournalEvent::AskAnsweredEvent { step, .. } => Some(step.get()),
                _ => None,
            })
            .collect();
        check_assert_eq!(actual, answers);
    }
    let finishes: Vec<_> = done
        .events
        .iter()
        .filter_map(|e| match e {
            JournalEvent::RunFinished { result, .. } => Some(*result),
            _ => None,
        })
        .collect();
    check_assert_eq!(finishes, vec![SlotIdx::new(1)]);
    for (slot, value) in [(1, 77), (2, 99)] {
        let bytes = done
            .events
            .iter()
            .rev()
            .find_map(|e| match e {
                JournalEvent::SlotWrittenEvent { slot: s, value, .. }
                    if *s == SlotIdx::new(slot) =>
                {
                    value.as_deref()
                }
                _ => None,
            })
            .ok_or("missing answer value")?;
        check_assert_eq!(
            postcard::from_bytes::<SlotValue>(bytes)?,
            SlotValue::I64(value)
        );
    }
    f.delete_copy()?;
    f.finish()
}
