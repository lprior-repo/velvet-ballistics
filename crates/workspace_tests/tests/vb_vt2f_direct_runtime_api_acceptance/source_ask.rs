use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use super::*;
use vb_compile::compile_workflow;

#[test]
fn canonical_named_ask_ticket_and_answer() -> Result<(), String> {
    let source = r#"
version: velvet-ballistics/v1
name: suspend
when:
  manual: {}
steps:
  - id: seed
    set:
      output: alias
      value: "42"
  - id: clock
    set:
      output: duration
      value: "600000"
  - id: question
    ask:
      prompt: "$alias"
      timeout: "$steps.clock"
  - id: done
    finish:
      result: "$seed"
"#;

    let compiled =
        compile_workflow(source.as_bytes()).map_err(|e| format!("compile failed: {e:?}"))?;

    try_assert_eq!(compiled.node_count(), 5)?;

    let node_question = compiled.node(StepIdx::new(2)).ok_or("node 2 missing")?;
    try_assert_eq!(node_question.id, StepIdx::new(2))?;
    try_assert_eq!(
        node_question.routing.next,
        NodeContinuation::Step(StepIdx::new(3))
    )?;

    let CompiledNodeKind::Ask {
        prompt,
        timeout_slot,
    } = &node_question.kind
    else {
        return Err("node 2 should be Ask".into());
    };
    try_assert_eq!(*prompt, SlotIdx::new(0))?;
    try_assert_eq!(*timeout_slot, Deadline::Slot(SlotIdx::new(1)))?;

    let node_resume = compiled.node(StepIdx::new(3)).ok_or("node 3 missing")?;
    try_assert_eq!(node_resume.id, StepIdx::new(3))?;
    try_assert_eq!(
        node_resume.routing.next,
        NodeContinuation::Step(StepIdx::new(4))
    )?;
    let CompiledNodeKind::AskResume { answer } = &node_resume.kind else {
        return Err("node 3 should be AskResume".into());
    };
    let answer_slot = *answer;
    try_assert_eq!(node_question.output, NodeOutput::Slot(answer_slot))?;
    try_assert_eq!(node_resume.output, NodeOutput::Slot(answer_slot))?;

    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
        .map_err(|err| format!("valid test configuration: {err:?}"))?;
    let run = RunId::new(2001);
    runtime
        .submit_direct(run, compiled)
        .map_err(|e| e.to_string())?;
    run_one_tick(&mut runtime)?;

    let ticket = runtime
        .lookup_pending_ask_ticket(run, StepIdx::new(2))
        .ok_or("expected pending ticket")?;
    try_assert_eq!(ticket.run(), run)?;
    try_assert_eq!(ticket.ask_step(), StepIdx::new(2))?;
    try_assert_eq!(ticket.resume_step(), StepIdx::new(3))?;
    try_assert_eq!(ticket.answer_slot(), answer_slot)?;

    let answer = AskAnswer::new(
        ticket,
        ticket.answer_slot(),
        SlotValue::I64(99),
        Taint::Clean,
    );
    runtime.answer_ask(answer).map_err(|e| e.to_string())?;
    run_one_tick(&mut runtime)?;

    try_assert_eq!(runtime.counters_snapshot().runs_completed, 1)?;
    try_assert_eq!(runtime.counters_snapshot().runs_failed, 0)?;

    let events = journal_events(&journal)?;
    ensure!(events.contains(&RuntimeJournalEvent::AskScheduled {
        run,
        step: StepIdx::new(2)
    }))?;
    ensure!(events.contains(&RuntimeJournalEvent::AskAnswered {
        run,
        step: StepIdx::new(2),
        slot: answer_slot
    }))?;
    ensure!(events.contains(&RuntimeJournalEvent::SlotWritten {
        run,
        slot: answer_slot,
        value: encoded(&SlotValue::I64(99))?,
        taint: Taint::Clean,
        extra: None
    }))?;

    Ok(())
}
