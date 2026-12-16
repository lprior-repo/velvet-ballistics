use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use vb_core::action::{ActionFailureCode, ActionOutputReady, ActionTicket};
use vb_core::{CompiledNodeKind, CompiledWorkflow, SlotValue, StepIdx, StepState, Taint};
use vb_runtime::recovery::RuntimeRecoveryProduct;
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::AskAnswer;
use vb_storage::JournalEvent;

use super::support::{
    RUN, TestResult, action_step, ask_step, contract, drain_until_completed, finish_result_slot,
    live_routed_failure_prefix, open, pending_ask, recorded_slot_writes, routed_failure_source,
    scratch_store, submit,
};

#[test]
fn recovery_matches_live_rows_after_the_handler_answer_and_resume() -> TestResult {
    let source = routed_failure_source().replace(
        "  - id: done",
        "  - id: after\n    do: {action: '0', input: '$recovered'}\n  - id: done",
    );
    let workflow = vb_compile::compile_workflow(source.as_bytes())?;
    let work = action_step(&workflow)?;
    let ask = ask_step(&workflow)?;
    let after = (0..workflow.node_count())
        .map(StepIdx::new)
        .find(|step| {
            *step != work
                && matches!(
                    workflow.node(*step).map(|node| &node.kind),
                    Some(CompiledNodeKind::Do { .. })
                )
        })
        .ok_or("action after the handler answer")?;
    let contracts = [contract()?];
    let directory = tempfile::tempdir()?;
    let (journal, mut live) = open(directory.path())?;
    submit(&journal, &mut live, &workflow, &contracts)?;
    let ticket = pending_action(&live, work)?;
    live.fail_action(ticket, ActionFailureCode::InvalidInput.into())?;
    let ticket = pending_ask(&mut live, ask)?;
    live.answer_ask(AskAnswer::new(
        ticket,
        ticket.answer_slot(),
        SlotValue::I64(99),
        Taint::Clean,
    ))?;
    live.tick_all()?;
    let downstream = pending_action(&live, after)?;
    let executed = live.inspect_run_state(RUN)?.frame.executed();
    try_assert_eq!(executed, 3, "seed, ask and AskResume, but not either Do")?;
    let before_completion = journal.events_for_run_full(RUN)?;
    let answered = before_completion
        .iter()
        .position(|event| matches!(event, JournalEvent::StepSucceeded { step, .. } if *step == ask))
        .ok_or("answered ask commit")?;
    let answered_prefix = before_completion
        .get(..=answered)
        .ok_or("answered prefix range")?;
    complete_downstream(&mut live, &workflow, downstream)?;
    let reference = journal.events_for_run_full(RUN)?;
    let retained = journal.run_inputs(RUN)?.ok_or("retained inputs")?;

    for (prefix, ticket_committed) in [
        (answered_prefix, false),
        (before_completion.as_slice(), true),
    ] {
        let (_dir, reopened, mut recovered) =
            scratch_store(&workflow, prefix, &contracts, &retained)?;
        recovered.recover_and_resume(RUN)?;
        recovered.tick_all()?;
        let frame = &recovered.inspect_run_state(RUN)?.frame;
        try_assert_eq!(frame.step_state(work)?, StepState::Failed)?;
        try_assert_eq!(frame.pc(), after)?;
        try_assert_eq!(frame.executed(), executed)?;
        try_assert_eq!(*frame.read_slot(ticket.answer_slot())?, SlotValue::I64(99))?;
        try_assert_eq!(frame.read_taint(ticket.answer_slot())?, Taint::Clean)?;
        let restored = pending_action(&recovered, after)?;
        ensure!(restored.same_invocation(&downstream))?;
        ensure!(restored.fencing_token != 0, "dispatch must have a fence")?;
        if ticket_committed {
            try_assert_eq!(restored, downstream, "keep the exact durable ticket")?;
        }
        complete_downstream(&mut recovered, &workflow, restored)?;
        let mut rows = reopened.events_for_run_full(RUN)?;
        if !ticket_committed {
            // The reopened shard issues a fresh fence for an action that had
            // not yet been scheduled. Every other field must match live.
            let tail = rows.get_mut(prefix.len()..).ok_or("recovered tail")?;
            for row in tail {
                if let JournalEvent::ActionScheduledTicket { ticket, .. }
                | JournalEvent::ActionCompletedEnvelope { ticket, .. } = row
                {
                    try_assert_eq!(
                        *ticket,
                        restored,
                        "rows must bind to the newly issued ticket"
                    )?;
                    ticket.fencing_token = downstream.fencing_token;
                }
            }
        }
        try_assert_eq!(
            rows,
            reference,
            "recovery must not repeat either suspension"
        )?;
    }
    Ok(())
}

fn pending_action(runtime: &Runtime, step: StepIdx) -> TestResult<ActionTicket> {
    runtime
        .lookup_pending_action_ticket(RUN, u64::from(step.get()))
        .ok_or_else(|| format!("action {step:?} did not suspend").into())
}

fn complete_downstream(
    runtime: &mut Runtime,
    plan: &CompiledWorkflow,
    ticket: ActionTicket,
) -> TestResult {
    let output_slot = plan
        .node(ticket.step)
        .and_then(|node| node.output.slot())
        .ok_or("action output slot")?;
    let value = SlotValue::I64(133);
    runtime.complete_action_with_output(
        ticket,
        ActionOutputReady {
            output_slot,
            value,
            taint: Taint::Clean,
            encoded_len: u32::try_from(postcard::to_allocvec(&value)?.len())?,
        },
    )?;
    drain_until_completed(runtime)
}

#[test]
fn recovered_unrouted_action_failure_restores_the_handler_without_reissuing_the_action()
-> TestResult {
    let workflow = vb_compile::compile_workflow(routed_failure_source().as_bytes())?;
    let work = action_step(&workflow)?;
    let ask = ask_step(&workflow)?;
    let finish = finish_result_slot(&workflow)?;
    let (prefix, live_ticket, inputs) = live_routed_failure_prefix(&workflow, ask)?;
    let (_directory, journal, mut runtime) =
        scratch_store(&workflow, &prefix, &[contract()?], &inputs)?;

    ensure!(matches!(
        runtime.recover_product(RUN)?,
        RuntimeRecoveryProduct::Resumable(_)
    ))?;
    runtime.recover_and_resume(RUN)?;
    let ticket = pending_ask(&mut runtime, ask)?;
    try_assert_eq!(
        ticket,
        live_ticket,
        "recovery must preserve the recorded ask boundary identity"
    )?;
    let recovered = runtime.inspect_run_state(RUN)?;
    try_assert_eq!(
        recovered.frame.step_state(work)?,
        StepState::Failed,
        "recovered failure must keep the failed step state"
    )?;
    try_assert_eq!(
        recovered.frame.step_state(ask)?,
        StepState::Asking,
        "recovered run must resume inside the authored handler"
    )?;
    let tail = journal
        .events_for_run_full(RUN)?
        .get(prefix.len()..)
        .ok_or("tail range")?
        .to_vec();
    try_assert_eq!(
        tail.iter()
            .filter(|event| matches!(event, JournalEvent::ActionScheduledTicket { .. }))
            .count(),
        0,
        "recovery must not reissue the resolved action"
    )?;
    ensure!(
        !tail
            .iter()
            .any(|event| matches!(event, JournalEvent::StepStarted { step, .. } if *step == work)),
        "recovery must not re-drive the failed action step"
    )?;

    runtime.answer_ask(AskAnswer::new(
        ticket,
        ticket.answer_slot(),
        SlotValue::I64(99),
        Taint::Clean,
    ))?;
    drain_until_completed(&mut runtime)?;
    let finished = journal
        .events_for_run_full(RUN)?
        .iter()
        .find_map(|event| match event {
            JournalEvent::RunFinished { result, .. } => Some(*result),
            _ => None,
        })
        .ok_or("handler must finish the recovered run")?;
    try_assert_eq!(finished, finish)?;
    try_assert_eq!(runtime.counters_snapshot().runs_completed, 1)?;
    try_assert_eq!(
        tail.iter()
            .filter(|event| matches!(
                event,
                JournalEvent::RunAdmission { .. } | JournalEvent::RunAdmissionBudget { .. }
            ))
            .count(),
        0,
        "recovery must not re-evaluate the recorded admission policy"
    )?;
    try_assert_eq!(
        journal.events_for_run_full(RUN)?.get(..prefix.len()),
        Some(prefix.as_slice()),
        "recovery must not rewrite durable evidence"
    )?;
    Ok(())
}

#[test]
fn recovered_started_handler_resumes_without_reissuing_the_action() -> TestResult {
    let directory = tempfile::tempdir()?;
    let workflow = vb_compile::compile_workflow(routed_failure_source().as_bytes())?;
    let work = action_step(&workflow)?;
    let ask = ask_step(&workflow)?;
    let answer_slot = workflow
        .node(ask)
        .ok_or("handler Ask node")?
        .output
        .slot()
        .ok_or("handler Ask answer slot")?;
    let handler = workflow
        .node(work)
        .ok_or("work step node")?
        .routing
        .error
        .handler()
        .ok_or("workflow must route the failure")?;
    let (prefix, inputs, live_executed) = {
        let (journal, mut runtime) = open(directory.path())?;
        submit(&journal, &mut runtime, &workflow, &[contract()?])?;
        let ticket = runtime
            .lookup_pending_action_ticket(RUN, u64::from(work.get()))
            .ok_or("scheduled action ticket")?;
        runtime.fail_action(ticket, ActionFailureCode::InvalidInput.into())?;
        pending_ask(&mut runtime, ask)?;
        let live_executed = runtime.inspect_run_state(RUN)?.frame.executed();
        try_assert_eq!(live_executed, 2, "seed step, then the handler ask")?;
        let inputs = journal.run_inputs(RUN)?.ok_or("retained inputs absent")?;
        let events = journal.events_for_run_full(RUN)?;
        let failed = events
            .iter()
            .position(|event| matches!(event, JournalEvent::ActionFailedEvent { .. }))
            .ok_or("ActionFailed evidence")?;
        let started = events
            .iter()
            .enumerate()
            .skip(failed)
            .find_map(|(index, event)| match event {
                JournalEvent::StepStarted { step, .. } if *step == handler => Some(index),
                _ => None,
            })
            .ok_or("handler StepStarted evidence")?;
        (
            events.get(..=started).ok_or("prefix range")?.to_vec(),
            inputs,
            live_executed,
        )
    };

    let (_scratch, journal, mut runtime) =
        scratch_store(&workflow, &prefix, &[contract()?], &inputs)?;
    ensure!(matches!(
        runtime.recover_product(RUN)?,
        RuntimeRecoveryProduct::Resumable(_)
    ))?;
    runtime.recover_and_resume(RUN)?;
    runtime.tick_all()?;
    let ticket = pending_ask(&mut runtime, ask)?;
    let recovered = runtime.inspect_run_state(RUN)?;
    try_assert_eq!(
        recovered.frame.step_state(work)?,
        StepState::Failed,
        "the journal-authorized failure must replay as Failed"
    )?;
    try_assert_eq!(
        recovered.frame.step_state(ask)?,
        StepState::Asking,
        "recovered run must resume inside the already-started handler"
    )?;
    try_assert_eq!(
        recovered.frame.executed(),
        live_executed,
        "the recovered count equals the uninterrupted run's: earlier steps stay charged and the handler body runs once"
    )?;
    let events = journal.events_for_run_full(RUN)?;
    let tail = events.get(prefix.len()..).ok_or("tail range")?;
    ensure!(
        !tail.iter().any(|event| matches!(
            event,
            JournalEvent::RunFailedEvent { .. } | JournalEvent::RetryCheckpoint { .. }
        )),
        "an already-started handler must resume, not terminalize the run"
    )?;
    try_assert_eq!(
        tail.iter()
            .filter(|event| matches!(event, JournalEvent::ActionScheduledTicket { .. }))
            .count(),
        0,
        "an already-started handler must not reissue the action"
    )?;
    try_assert_eq!(
        tail.iter()
            .filter(|event| matches!(event, JournalEvent::AskScheduledEvent { .. }))
            .count(),
        1,
        "the handler ask must suspend exactly once"
    )?;
    try_assert_eq!(
        events
            .iter()
            .filter(
                |event| matches!(event, JournalEvent::StepStarted { step, .. } if *step == handler)
            )
            .count(),
        1,
        "the journal-authorized handler entry must not be re-journaled"
    )?;
    runtime.answer_ask(AskAnswer::new(
        ticket,
        ticket.answer_slot(),
        SlotValue::I64(99),
        Taint::Clean,
    ))?;
    drain_until_completed(&mut runtime)?;
    try_assert_eq!(runtime.counters_snapshot().runs_completed, 1)?;
    let events = journal.events_for_run_full(RUN)?;
    let answered_seq = events
        .iter()
        .find_map(|event| match event {
            JournalEvent::AskAnsweredEvent {
                run,
                seq,
                step,
                attempt,
            } if *run == RUN && *step == ask && *attempt == 1 => Some(*seq),
            _ => None,
        })
        .ok_or("durable handler AskAnswered event missing")?;
    let answer_writes = recorded_slot_writes(&events, answer_slot)?;
    try_assert_eq!(
        answer_writes.len(),
        2,
        "handler answer slot must preserve both durable writes"
    )?;
    ensure!(answer_writes.iter().all(|(_, value, taint, attempt)| {
        *value == SlotValue::I64(99) && *taint == Taint::Clean && *attempt == 1
    }))?;
    try_assert_eq!(
        answer_writes.first().map(|(seq, _, _, _)| seq.get()),
        Some(
            answered_seq
                .get()
                .checked_sub(1)
                .ok_or("answer seq underflow")?
        ),
        "the answer value write immediately precedes AskAnswered"
    )?;
    let finished = events
        .iter()
        .find_map(|event| match event {
            JournalEvent::RunFinished { result, .. } => Some(*result),
            _ => None,
        })
        .ok_or("resumed handler must finish the run")?;
    try_assert_eq!(finished, finish_result_slot(&workflow)?)?;
    ensure!(events.iter().any(|event| matches!(
        event,
        JournalEvent::RunFinished { run, result, attempt, .. }
            if *run == RUN && *result == finished && *attempt == 1
    )))?;
    let result_writes = recorded_slot_writes(&events, finished)?;
    try_assert_eq!(result_writes.len(), 1)?;
    ensure!(result_writes.iter().all(|(_, value, taint, attempt)| {
        *value == SlotValue::I64(42) && *taint == Taint::Clean && *attempt == 1
    }))?;
    Ok(())
}
