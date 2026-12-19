use velvet_ballistics_workspace_tests::try_assert_eq;

use vb_core::{CompiledNodeKind as K, SlotValue, StepIdx, Taint};
use vb_runtime::{RuntimeError, runtime::Runtime, shard::AskAnswer};
use vb_storage::JournalEvent;

use crate::support::{
    ASK_SOURCE, RUN, TestResult, counter_sequence, open, repeat_nodes, replay, started, submission,
};

#[test]
fn repeat_ask_attempts_replay_counter_and_secret_result_taint() -> TestResult {
    let workflow = vb_compile::compile_workflow(ASK_SOURCE.as_bytes())?;
    let nodes = repeat_nodes(&workflow, 2)?;
    let submission = submission(ASK_SOURCE, &workflow)?;
    let directory = tempfile::tempdir()?;
    let (journal, mut runtime) = open(directory.path())?;
    journal.commit_run_submission(&submission, vb_core::RuntimePolicy::Strict)?;
    runtime.recover_and_resume(RUN)?;
    let ask = workflow
        .to_parts()
        .nodes
        .iter()
        .find_map(|node| matches!(node.kind, K::Ask { .. }).then_some(node.id))
        .ok_or("repeat ask node")?;
    let first = loop_ask(&mut runtime, ask)?;
    runtime.answer_ask(AskAnswer::new(
        first,
        first.answer_slot(),
        SlotValue::I64(73),
        Taint::DerivedFromSecret,
    ))?;
    let second = loop_ask(&mut runtime, ask)?;
    assert_distinct_schedule_authority(&runtime, &journal, first, second)?;
    runtime.answer_ask(AskAnswer::new(
        second,
        second.answer_slot(),
        SlotValue::I64(74),
        Taint::DerivedFromSecret,
    ))?;
    for _ in 0..128 {
        runtime.tick_all()?;
        try_assert_eq!(runtime.counters_snapshot().runs_failed, 0)?;
        if runtime.counters_snapshot().runs_completed == 1 {
            break;
        }
    }
    try_assert_eq!(runtime.counters_snapshot().runs_completed, 1)?;
    let events = journal.events_for_run_full(RUN)?;
    drop(runtime);
    drop(journal);

    let (journal, _runtime) = open(directory.path())?;
    try_assert_eq!(journal.events_for_run_full(RUN)?, events)?;
    try_assert_eq!(started(&events, nodes.body), 2)?;
    try_assert_eq!(
        counter_sequence(&events, nodes.attempt)?,
        vec![(2, 0), (2, 1), (2, 2)]
    )?;
    let frame = replay(&events, &workflow)?
        .ok_or("ask repeat replay skipped")?
        .into_frame();
    try_assert_eq!(frame.pc(), nodes.terminal)?;
    try_assert_eq!(frame.read_slot(nodes.result)?, &SlotValue::I64(74))?;
    try_assert_eq!(frame.read_taint(nodes.result)?, Taint::DerivedFromSecret)?;
    Ok(())
}

fn assert_distinct_schedule_authority(
    runtime: &Runtime,
    journal: &vb_storage::FjallJournal,
    first: vb_runtime::shard::AskTicket,
    second: vb_runtime::shard::AskTicket,
) -> TestResult {
    let before = journal.events_for_run_full(RUN)?;
    let scheduled: Vec<_> = before
        .iter()
        .filter_map(|event| match event {
            JournalEvent::AskScheduledEvent { run, step, seq, .. } => Some((*run, *step, *seq)),
            _ => None,
        })
        .collect();
    try_assert_eq!(first.answer_slot(), second.answer_slot())?;
    try_assert_eq!(
        scheduled,
        [
            (RUN, first.ask_step(), first.boundary_seq()),
            (RUN, first.ask_step(), second.boundary_seq())
        ]
    )?;
    velvet_ballistics_workspace_tests::ensure!(first.boundary_seq() < second.boundary_seq())?;
    try_assert_eq!(
        runtime.answer_ask(AskAnswer::new(
            first,
            first.answer_slot(),
            SlotValue::I64(99),
            Taint::Clean
        )),
        Err(RuntimeError::InvalidActionCompletion)
    )?;
    try_assert_eq!(journal.events_for_run_full(RUN)?, before)?;
    try_assert_eq!(runtime.current_pending_ask_ticket(RUN), Some(second))?;
    Ok(())
}

fn loop_ask(runtime: &mut Runtime, ask: StepIdx) -> TestResult<vb_runtime::shard::AskTicket> {
    for _ in 0..128 {
        runtime.tick_all()?;
        try_assert_eq!(runtime.counters_snapshot().runs_failed, 0)?;
        if let Some(ticket) = runtime.lookup_pending_ask_ticket(RUN, ask) {
            return Ok(ticket);
        }
    }
    Err("repeat ask boundary not reached".into())
}
