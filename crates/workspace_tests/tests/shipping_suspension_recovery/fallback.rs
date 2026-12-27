use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use vb_core::{CompiledNodeKind, CompiledWorkflow, SlotValue, StepIdx, StepState, Taint};
use vb_storage::JournalEvent;

use super::support::{
    RUN, TestResult, drain_until_completed, finish_result_slot, node_with, open,
    recorded_slot_writes, scratch_store, submit_with_inputs,
};

fn wait_failure_source(operands: &str) -> String {
    format!(
        "version: velvet-ballistics/v1
name: shipping_failed_wait_replay
when: {{manual: {{}}}}
inputs:
  invalid: {{is: any}}
steps:
  - id: delay
    set: {{output: delay, value: '0'}}
  - id: bad_wait
    on_error: {{handler: recovered}}
    wait: {{{operands}}}
  - id: recovered
    wait: {{event: '$step.delay', timeout: '$step.delay'}}
  - id: done
    finish: {{result: '$step.delay'}}
"
    )
}

#[test]
fn resolved_timer_recovers_after_a_durably_failed_wait() -> TestResult {
    for operands in [
        "event: '$input.invalid', timeout: '$step.delay'",
        "timeout: '$input.invalid'",
    ] {
        let workflow = vb_compile::compile_workflow(wait_failure_source(operands).as_bytes())?;
        let failed = node_with(&workflow, |kind| {
            matches!(
                kind,
                CompiledNodeKind::WaitUntil { .. } | CompiledNodeKind::WaitEvent { .. }
            )
        })?;
        let timer = workflow
            .node(failed)
            .and_then(|node| node.routing.next.step())
            .ok_or("wait after the failed one")?;
        let invalid = workflow.input_slots().first().ok_or("invalid input")?.slot;
        let directory = tempfile::tempdir()?;
        let (journal, mut live) = open(directory.path())?;
        submit_with_inputs(
            &journal,
            &mut live,
            &workflow,
            &[],
            Box::new([(invalid, SlotValue::Bool(true))]),
        )?;
        let frame = &live.inspect_run_state(RUN)?.frame;
        try_assert_eq!(frame.step_state(failed)?, StepState::Failed)?;
        let executed = frame.executed();
        try_assert_eq!(executed, 3, "seed, synchronous failure route, handler wait")?;
        let suspended = journal.events_for_run_full(RUN)?;
        let retained = journal.run_inputs(RUN)?.ok_or("retained inputs")?;
        {
            let (_dir, reopened, mut recovered) =
                scratch_store(&workflow, &suspended, &[], &retained)?;
            recovered.recover_and_resume(RUN)?;
            recovered.tick_all()?;
            try_assert_eq!(recovered.inspect_run_state(RUN)?.frame.executed(), executed)?;
            try_assert_eq!(reopened.events_for_run_full(RUN)?, suspended)?;
        }
        fire_timer(&mut live)?;
        let rows = journal.events_for_run_full(RUN)?;
        let resolved = rows
            .iter()
            .position(
                |row| matches!(row, JournalEvent::WaitResolvedEvent { step, .. } if *step == timer),
            )
            .ok_or("timer resolution receipt")?;
        let prefix = rows.get(..=resolved).ok_or("resolved prefix")?;
        reject_wrong_activation(&workflow, prefix, &retained, failed, timer)?;
        let (_dir, reopened, mut recovered) = scratch_store(&workflow, prefix, &[], &retained)?;
        recovered.recover_and_resume(RUN)?;
        drain_until_completed(&mut recovered)?;
        let rows = reopened.events_for_run_full(RUN)?;
        try_assert_eq!(rows.get(..prefix.len()), Some(prefix))?;
        let tail = rows.get(prefix.len()..).ok_or("resumed tail")?;
        ensure!(!tail.iter().any(|row| matches!(
            row,
            JournalEvent::WaitScheduledEvent { .. } | JournalEvent::WaitResolvedEvent { .. }
        )))?;
        assert_result(&workflow, &rows, SlotValue::I64(0), Taint::Clean)?;
    }
    Ok(())
}

const INPUT_BRANCH: &str = r#"version: velvet-ballistics/v1
name: shipping_input_branch_replay
when: {manual: {}}
inputs:
  choice: {is: number, secret: true}
vars: {marker: selected}
steps:
  - id: delay
    set: {output: delay, value: '0'}
  - id: route
    choose:
      branches:
        - when: '$input.choice == 7 and contains($vars.marker, "lect")'
          steps:
            - id: selected
              set: {output: selected, value: '$input.choice'}
            - id: gate
              wait: {event: '$step.delay', timeout: '$step.delay'}
      otherwise: done
  - id: done
    finish: {result: '$step.delay'}
"#;

#[test]
fn retained_input_seeds_the_branch_before_a_timed_event_wait() -> TestResult {
    let workflow = vb_compile::compile_workflow(INPUT_BRANCH.as_bytes())?;
    let input = workflow.input_slots().first().ok_or("choice input")?.slot;
    let wait = timed_event(&workflow)?;
    let directory = tempfile::tempdir()?;
    let (journal, mut live) = open(directory.path())?;
    submit_with_inputs(
        &journal,
        &mut live,
        &workflow,
        &[],
        Box::new([(input, SlotValue::I64(7))]),
    )?;
    let live_state = live.inspect_run_state(RUN)?;
    try_assert_eq!(live_state.frame.step_state(wait)?, StepState::Waiting)?;
    let inputs = journal.run_inputs(RUN)?.ok_or("retained inputs")?;
    let prefix = journal.events_for_run_full(RUN)?;
    let (_dir, reopened, mut recovered) = scratch_store(&workflow, &prefix, &[], &inputs)?;
    recovered.recover_and_resume(RUN)?;
    recovered.tick_all()?;
    let state = recovered.inspect_run_state(RUN)?;
    try_assert_eq!(state.frame.pc(), wait)?;
    try_assert_eq!(*state.frame.read_slot(input)?, SlotValue::I64(7))?;
    try_assert_eq!(state.frame.read_taint(input)?, Taint::Secret)?;
    let selected = node_with(&workflow, |kind| {
        matches!(kind, CompiledNodeKind::EvalExpr { .. })
    })?;
    let output = workflow
        .node(selected)
        .and_then(|node| node.output.slot())
        .ok_or("selected output")?;
    try_assert_eq!(*state.frame.read_slot(output)?, SlotValue::I64(7))?;
    try_assert_eq!(state.frame.read_taint(output)?, Taint::Secret)?;
    let rows = reopened.events_for_run_full(RUN)?;
    try_assert_eq!(rows.get(..prefix.len()), Some(prefix.as_slice()))?;
    try_assert_eq!(
        rows.iter()
            .filter(|row| matches!(row,
                JournalEvent::WaitScheduledEvent { step, .. } if *step == wait
            ))
            .count(),
        1
    )?;
    fire_timer(&mut recovered)?;
    drain_until_completed(&mut recovered)?;
    assert_result(
        &workflow,
        &reopened.events_for_run_full(RUN)?,
        SlotValue::I64(0),
        Taint::Clean,
    )
}

#[test]
fn retained_branch_cannot_finish_before_the_durable_success_target() -> TestResult {
    let workflow = vb_compile::compile_workflow(INPUT_BRANCH.as_bytes())?;
    let input = workflow.input_slots().first().ok_or("choice input")?.slot;
    let unreachable = timed_event(&workflow)?;
    let directory = tempfile::tempdir()?;
    let (journal, mut live) = open(directory.path())?;
    submit_with_inputs(
        &journal,
        &mut live,
        &workflow,
        &[],
        Box::new([(input, SlotValue::I64(8))]),
    )?;
    drain_until_completed(&mut live)?;
    let mut prefix = journal.events_for_run_full(RUN)?;
    let Some(JournalEvent::RunFinished { seq, .. }) = prefix.pop() else {
        return Err("expected the alternate branch to finish".into());
    };
    prefix.push(JournalEvent::StepSucceeded {
        run: RUN,
        seq,
        step: unreachable,
        output: vb_core::SlotIdx::ZERO,
    });
    let retained = journal.run_inputs(RUN)?.ok_or("retained inputs")?;
    let (_dir, reopened, runtime) = scratch_store(&workflow, &prefix, &[], &retained)?;
    let result = runtime.recover_product(RUN);
    ensure!(
        matches!(&result, Err(vb_runtime::RuntimeError::Recovery { error })
            if error.contains("replay finished before the journaled success boundary")
        ),
        "a successful step on the unselected route must not authorize recovery: {result:?}"
    )?;
    try_assert_eq!(reopened.events_for_run_full(RUN)?, prefix)?;
    Ok(())
}

fn reject_wrong_activation(
    workflow: &CompiledWorkflow,
    prefix: &[JournalEvent],
    retained: &vb_storage::RunInputsRecord,
    failed: StepIdx,
    timer: StepIdx,
) -> TestResult {
    let mut wrong = prefix.to_vec();
    let step = wrong
        .iter_mut()
        .find_map(|row| match row {
            JournalEvent::StepFailed { step, .. } if *step == failed => Some(step),
            _ => None,
        })
        .ok_or("missing durable wait failure")?;
    *step = timer;
    let (_dir, reopened, runtime) = scratch_store(workflow, &wrong, &[], retained)?;
    try_assert_eq!(
        runtime.recover_and_resume(RUN),
        Err(vb_runtime::RuntimeError::RecoveryCannotResume {
            reason: String::from("execution_accounting_unproven"),
        }),
        "wrong activation must not authorize recovery"
    )?;
    try_assert_eq!(reopened.events_for_run_full(RUN)?, wrong)?;
    Ok(())
}

fn timed_event(workflow: &CompiledWorkflow) -> TestResult<StepIdx> {
    node_with(workflow, |kind| {
        matches!(
            kind,
            CompiledNodeKind::WaitEvent {
                timeout_slot: vb_core::Deadline::Slot(_),
                ..
            }
        )
    })
}

fn fire_timer(runtime: &mut vb_runtime::runtime::Runtime) -> TestResult {
    let timer = runtime.capture_timer_entry(RUN)?;
    runtime.timer_entry_fired(timer)?;
    runtime.tick_all()?;
    Ok(())
}

fn assert_result(
    workflow: &CompiledWorkflow,
    rows: &[JournalEvent],
    value: SlotValue,
    taint: Taint,
) -> TestResult {
    let expected = finish_result_slot(workflow)?;
    let last = rows.last().ok_or("missing terminal row")?;
    ensure!(matches!(last, JournalEvent::RunFinished { result, .. } if *result == expected))?;
    let values = recorded_slot_writes(rows, expected)?;
    let (_, actual, actual_taint, _) = values.last().ok_or("missing result capture")?;
    try_assert_eq!((*actual, *actual_taint), (value, taint))?;
    Ok(())
}
