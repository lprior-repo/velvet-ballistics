#![forbid(unsafe_code)]

use vb_compile::compile_workflow;
use vb_core::workflow::{ErrorRouting, NodeContinuation, NodeOutput};
use vb_core::{
    CapabilitySet, CompiledNodeKind, CompiledWorkflow, RunId, SlotIdx, SlotValue, StepBudget,
    StepIdx, ValueStore, new_run_frame,
};
use vb_runtime::engine::{
    EvidenceCollector, EvidenceEvent, RetryPolicy, RuntimeSignal, drive_deterministic_full,
};
use vb_runtime::primitives::collect::CollectStates;

const REPEAT_SOURCE: &str = r#"version: velvet-ballistics/v1
name: f1_repeat_counter_ownership
when:
  manual: {}
steps:
  - id: first
    set:
      output: answer
      value: "42"
  - id: bounded_repeat
    repeat:
      max_attempts: 3
      steps:
        - id: body_value
          set:
            output: body_result
            value: "12884901888"
  - id: done
    finish:
      result: answer
"#;

fn compile_max1() -> Result<CompiledWorkflow, Box<dyn std::error::Error + Send + Sync>> {
    let src = REPEAT_SOURCE.replace("max_attempts: 3", "max_attempts: 1");
    compile_workflow(src.as_bytes()).map_err(|e| format!("compile failed: {e:?}").into())
}

fn compile_max3() -> Result<CompiledWorkflow, Box<dyn std::error::Error + Send + Sync>> {
    compile_workflow(REPEAT_SOURCE.as_bytes()).map_err(|e| format!("compile failed: {e:?}").into())
}

fn drive_and_observe(
    workflow: &CompiledWorkflow,
    step_budget: u64,
) -> Result<(RuntimeSignal, Vec<EvidenceEvent>), Box<dyn std::error::Error + Send + Sync>> {
    let mut frame = new_run_frame(RunId::new(1), workflow)?;
    let mut store = ValueStore::new();
    let mut evidence = EvidenceCollector::new();
    let mut collect_states = CollectStates::new();
    let mut budget = StepBudget::new(step_budget);

    let signal = drive_deterministic_full(
        workflow,
        &mut frame,
        &mut budget,
        &mut store,
        &[],
        RetryPolicy::NEVER,
        &mut evidence,
        &mut collect_states,
        &CapabilitySet::empty(),
        1,
    )?;

    let events = evidence.drain();
    Ok((signal, events))
}

fn find_repeat_slots(workflow: &CompiledWorkflow) -> Option<(StepIdx, StepIdx, SlotIdx, SlotIdx)> {
    let parts = workflow.to_parts();
    for node in &parts.nodes {
        if let CompiledNodeKind::RepeatStart { body, .. } = &node.kind {
            let owner = node.id;
            for check_node in &parts.nodes {
                if let CompiledNodeKind::RepeatCheck { attempt_slot, .. } = &check_node.kind {
                    if check_node.routing.next.step() == Some(*body) {
                        let body_node = parts.nodes.iter().find(|n| n.id == *body)?;
                        let body_output = body_node.output.slot()?;
                        return Some((owner, *body, *attempt_slot, body_output));
                    }
                }
            }
        }
    }
    None
}

fn find_check_and_done(workflow: &CompiledWorkflow) -> Option<(StepIdx, StepIdx)> {
    let parts = workflow.to_parts();
    let check = parts
        .nodes
        .iter()
        .find(|n| matches!(&n.kind, CompiledNodeKind::RepeatCheck { .. }))?;
    let done = parts
        .nodes
        .iter()
        .find(|n| matches!(&n.kind, CompiledNodeKind::Finish { .. }))?;
    Some((check.id, done.id))
}

fn expect_repeat_counter_foreign_write(
    result: Result<CompiledWorkflow, vb_core::WorkflowError>,
    owner: StepIdx,
    writer: StepIdx,
    slot: SlotIdx,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    match result {
        Ok(_) => Err("expected RepeatCounterForeignWrite error, got Ok".into()),
        Err(vb_core::WorkflowError::RepeatCounterForeignWrite {
            owner: e_owner,
            writer: e_writer,
            slot: e_slot,
        }) => {
            if e_owner != owner || e_writer != writer || e_slot != slot {
                return Err(format!(
                    "expected RepeatCounterForeignWrite {{ owner: {owner:?}, writer: {writer:?}, slot: {slot:?} }}, got {{ owner: {e_owner:?}, writer: {e_writer:?}, slot: {e_slot:?} }}"
                )
                .into());
            }
            Ok(())
        }
        Err(other) => Err(format!("expected RepeatCounterForeignWrite, got {other:?}").into()),
    }
}

#[test]
fn repeat_max1_executes_once() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let workflow = compile_max1()?;
    let (_owner, body, counter_slot, body_output) =
        find_repeat_slots(&workflow).ok_or("could not find repeat slots")?;

    let original_parts = workflow.to_parts();

    let (signal, events) = drive_and_observe(&workflow, 64)?;

    match signal {
        RuntimeSignal::Finished(value) => {
            assert!(
                matches!(&value, SlotValue::I64(42)),
                "expected finished with 42, got {value:?}"
            );
        }
        other => return Err(format!("expected Finished, got {other:?}").into()),
    }

    let body_exec_count = events
        .iter()
        .filter(|event| matches!(event, EvidenceEvent::StepSucceeded { step, .. } if *step == body))
        .count();
    assert_eq!(body_exec_count, 1, "expected 1 body execution for max1");

    let counter_writes: Vec<SlotValue> = events
        .iter()
        .filter_map(|event| match event {
            EvidenceEvent::SlotWritten { slot, value, .. } if *slot == counter_slot => {
                Some(value.clone())
            }
            _ => None,
        })
        .collect();

    assert_eq!(
        counter_writes,
        vec![SlotValue::I64(4294967296), SlotValue::I64(4294967297)],
        "unexpected counter writes for max1"
    );

    assert_ne!(
        body_output, counter_slot,
        "body output must be distinct from counter slot"
    );

    assert_eq!(
        workflow.to_parts(),
        original_parts,
        "compiled workflow parts mutated during execution"
    );

    Ok(())
}

#[test]
fn repeat_max3_executes_three_times() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let workflow = compile_max3()?;
    let (_owner, body, counter_slot, body_output) =
        find_repeat_slots(&workflow).ok_or("could not find repeat slots")?;

    let original_parts = workflow.to_parts();

    let (signal, events) = drive_and_observe(&workflow, 64)?;

    match signal {
        RuntimeSignal::Finished(value) => {
            assert!(
                matches!(&value, SlotValue::I64(42)),
                "expected finished with 42, got {value:?}"
            );
        }
        other => return Err(format!("expected Finished, got {other:?}").into()),
    }

    let body_exec_count = events
        .iter()
        .filter(|event| matches!(event, EvidenceEvent::StepSucceeded { step, .. } if *step == body))
        .count();
    assert_eq!(body_exec_count, 3, "expected 3 body executions for max3");

    let counter_writes: Vec<SlotValue> = events
        .iter()
        .filter_map(|event| match event {
            EvidenceEvent::SlotWritten { slot, value, .. } if *slot == counter_slot => {
                Some(value.clone())
            }
            _ => None,
        })
        .collect();

    assert_eq!(
        counter_writes,
        vec![
            SlotValue::I64(12884901888),
            SlotValue::I64(12884901889),
            SlotValue::I64(12884901890),
            SlotValue::I64(12884901891)
        ],
        "unexpected counter writes for max3"
    );

    assert_ne!(
        body_output, counter_slot,
        "body output must be distinct from counter slot"
    );

    assert_eq!(
        workflow.to_parts(),
        original_parts,
        "compiled workflow parts mutated during execution"
    );

    Ok(())
}

/// MALFORMED-IR constructor test: body output slot aliased to repeat counter.
/// Not reachable from canonical source; validates try_from_parts invariant.
#[test]
fn repeat_body_output_mutated_to_counter() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let baseline = compile_max3()?;
    let (owner, body, counter_slot, _body_output) =
        find_repeat_slots(&baseline).ok_or("could not find repeat slots")?;

    let mut parts = baseline.to_parts();
    let body_node = parts
        .nodes
        .iter_mut()
        .find(|n| n.id == body)
        .ok_or("body node not found")?;
    body_node.output = NodeOutput::Slot(counter_slot);

    let result = CompiledWorkflow::try_from_parts(parts);
    expect_repeat_counter_foreign_write(result, owner, body, counter_slot)
}

/// MALFORMED-IR constructor test: body error slot aliased to repeat counter.
/// Not reachable from canonical source; validates try_from_parts invariant.
#[test]
fn repeat_body_error_slot_mutated_to_counter()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let baseline = compile_max3()?;
    let (owner, body, counter_slot, _body_output) =
        find_repeat_slots(&baseline).ok_or("could not find repeat slots")?;

    let mut parts = baseline.to_parts();
    let finish = parts
        .nodes
        .iter()
        .find(|n| matches!(&n.kind, CompiledNodeKind::Finish { .. }))
        .map(|n| n.id)
        .ok_or("finish node not found")?;
    let body_node = parts
        .nodes
        .iter_mut()
        .find(|n| n.id == body)
        .ok_or("body node not found")?;
    body_node.routing.error = ErrorRouting::Handler {
        handler: finish,
        error_slot: Some(counter_slot),
    };

    let result = CompiledWorkflow::try_from_parts(parts);
    expect_repeat_counter_foreign_write(result, owner, body, counter_slot)
}

/// MALFORMED-IR constructor test: owner error slot aliased to repeat counter.
/// Not reachable from canonical source; validates try_from_parts invariant.
#[test]
fn repeat_owner_error_slot_mutated_to_counter()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let baseline = compile_max3()?;
    let (owner, _body, counter_slot, _body_output) =
        find_repeat_slots(&baseline).ok_or("could not find repeat slots")?;

    let mut parts = baseline.to_parts();
    let finish = parts
        .nodes
        .iter()
        .find(|n| matches!(&n.kind, CompiledNodeKind::Finish { .. }))
        .map(|n| n.id)
        .ok_or("finish node not found")?;
    let owner_node = parts
        .nodes
        .iter_mut()
        .find(|n| n.id == owner)
        .ok_or("owner node not found")?;
    owner_node.routing.error = ErrorRouting::Handler {
        handler: finish,
        error_slot: Some(counter_slot),
    };

    let result = CompiledWorkflow::try_from_parts(parts);
    expect_repeat_counter_foreign_write(result, owner, owner, counter_slot)
}

/// MALFORMED-IR constructor test: check error slot aliased to repeat counter.
/// Not reachable from canonical source; validates try_from_parts invariant.
#[test]
fn repeat_check_error_slot_mutated_to_counter()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let baseline = compile_max3()?;
    let (owner, _body, counter_slot, _body_output) =
        find_repeat_slots(&baseline).ok_or("could not find repeat slots")?;

    let mut parts = baseline.to_parts();
    let finish = parts
        .nodes
        .iter()
        .find(|n| matches!(&n.kind, CompiledNodeKind::Finish { .. }))
        .map(|n| n.id)
        .ok_or("finish node not found")?;
    let check_node = parts
        .nodes
        .iter_mut()
        .find(|n| matches!(&n.kind, CompiledNodeKind::RepeatCheck { .. }))
        .ok_or("check node not found")?;
    let writer = check_node.id;
    check_node.routing.error = ErrorRouting::Handler {
        handler: finish,
        error_slot: Some(counter_slot),
    };

    let result = CompiledWorkflow::try_from_parts(parts);
    expect_repeat_counter_foreign_write(result, owner, writer, counter_slot)
}

/// MALFORMED-IR constructor test: check next edge severed.
/// Not reachable from canonical source; validates try_from_parts invariant.
#[test]
fn repeat_check_next_none() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let baseline = compile_max3()?;
    let (owner, _body, counter_slot, _body_output) =
        find_repeat_slots(&baseline).ok_or("could not find repeat slots")?;

    let mut parts = baseline.to_parts();
    let check_node = parts
        .nodes
        .iter_mut()
        .find(|n| matches!(&n.kind, CompiledNodeKind::RepeatCheck { .. }))
        .ok_or("check node not found")?;
    let writer = check_node.id;
    check_node.routing.next = NodeContinuation::End;

    let result = CompiledWorkflow::try_from_parts(parts);
    expect_repeat_counter_foreign_write(result, owner, writer, counter_slot)
}

/// MALFORMED-IR constructor test: check next edge bypasses body to done.
/// Not reachable from canonical source; validates try_from_parts invariant.
#[test]
fn repeat_check_next_done() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let baseline = compile_max3()?;
    let (owner, _body, counter_slot, _body_output) =
        find_repeat_slots(&baseline).ok_or("could not find repeat slots")?;

    let parts = baseline.to_parts();
    let done_step = parts
        .nodes
        .iter()
        .find(|n| matches!(&n.kind, CompiledNodeKind::Finish { .. }))
        .map(|n| n.id)
        .ok_or("done node not found")?;

    let mut parts = baseline.to_parts();
    let check_node = parts
        .nodes
        .iter_mut()
        .find(|n| matches!(&n.kind, CompiledNodeKind::RepeatCheck { .. }))
        .ok_or("check node not found")?;
    let writer = check_node.id;
    check_node.routing.next = NodeContinuation::Step(done_step);

    let result = CompiledWorkflow::try_from_parts(parts);
    expect_repeat_counter_foreign_write(result, owner, writer, counter_slot)
}

/// MALFORMED-IR constructor test: body node kind replaced with RetryCheck.
/// Uses valid forward edges (check, done) from baseline to isolate counter invariant.
/// Not reachable from canonical source; validates try_from_parts invariant.
#[test]
fn repeat_body_kind_retry_check() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let baseline = compile_max3()?;
    let (owner, body, counter_slot, _body_output) =
        find_repeat_slots(&baseline).ok_or("could not find repeat slots")?;
    let (check_id, done_id) =
        find_check_and_done(&baseline).ok_or("could not find check/done nodes")?;

    let mut parts = baseline.to_parts();
    let body_node = parts
        .nodes
        .iter_mut()
        .find(|n| n.id == body)
        .ok_or("body node not found")?;
    body_node.kind = CompiledNodeKind::RetryCheck {
        policy_slot: counter_slot,
        body: check_id,
        exhausted: done_id,
    };

    let result = CompiledWorkflow::try_from_parts(parts);
    expect_repeat_counter_foreign_write(result, owner, body, counter_slot)
}

/// MALFORMED-IR constructor test: body node kind replaced with ErrorHandler.
/// Uses valid forward edges (check, done) from baseline to isolate counter invariant.
/// Outer error_slot stays None; KIND.error_slot targets counter.
/// Not reachable from canonical source; validates try_from_parts invariant.
#[test]
fn repeat_body_kind_error_handler() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let baseline = compile_max3()?;
    let (owner, body, counter_slot, _body_output) =
        find_repeat_slots(&baseline).ok_or("could not find repeat slots")?;
    let (check_id, done_id) =
        find_check_and_done(&baseline).ok_or("could not find check/done nodes")?;

    let mut parts = baseline.to_parts();
    let body_node = parts
        .nodes
        .iter_mut()
        .find(|n| n.id == body)
        .ok_or("body node not found")?;
    body_node.kind = CompiledNodeKind::ErrorHandler {
        body: check_id,
        handler: done_id,
        error_slot: Some(counter_slot).into(),
    };

    let result = CompiledWorkflow::try_from_parts(parts);
    expect_repeat_counter_foreign_write(result, owner, body, counter_slot)
}

#[test]
fn repeat_counter_ask_resume_foreign_write() -> Result<(), Box<dyn std::error::Error + Send + Sync>>
{
    let src = REPEAT_SOURCE.replace(
        "  - id: bounded_repeat",
        r#"  - id: query
    ask:
      prompt: "0"
  - id: bounded_repeat"#,
    );

    let workflow = compile_workflow(src.as_bytes()).map_err(|e| format!("{e:?}"))?;

    let mut parts = workflow.to_parts();

    let (owner, _body, counter_slot, _body_output) =
        find_repeat_slots(&workflow).ok_or("missing repeat slots")?;

    let ask_resume_id = parts
        .nodes
        .iter()
        .find(|n| matches!(&n.kind, CompiledNodeKind::AskResume { .. }))
        .map(|n| n.id)
        .ok_or("AskResume node not found")?;

    let ask_node = parts
        .nodes
        .iter()
        .find(|n| n.id == ask_resume_id)
        .ok_or("AskResume node not found")?;
    assert_ne!(
        ask_node.output,
        NodeOutput::Slot(counter_slot),
        "original output should not be counter slot"
    );

    let original_output = ask_node.output;

    for node in &mut parts.nodes {
        if node.id == ask_resume_id {
            if let CompiledNodeKind::AskResume { answer } = &mut node.kind {
                *answer = counter_slot;
            }
        }
    }

    let ask_node_after = parts
        .nodes
        .iter()
        .find(|n| n.id == ask_resume_id)
        .ok_or("AskResume node not found")?;
    assert_eq!(
        ask_node_after.output, original_output,
        "output should stay the same after mutation"
    );

    expect_repeat_counter_foreign_write(
        CompiledWorkflow::try_from_parts(parts),
        owner,
        ask_resume_id,
        counter_slot,
    )
}

const REPEAT_SOURCE_WITH_TRAILING_SET: &str = r#"version: velvet-ballistics/v1
name: f1_repeat_counter_ownership
when:
  manual: {}
steps:
  - id: first
    set:
      output: answer
      value: "42"
  - id: bounded_repeat
    repeat:
      max_attempts: 3
      steps:
        - id: body_value
          set:
            output: body_result
            value: "12884901888"
  - id: trailing_set
    set:
      output: tail_result
      value: "77"
  - id: done
    finish:
      result: answer
"#;

fn compile_with_trailing_set() -> Result<CompiledWorkflow, Box<dyn std::error::Error + Send + Sync>>
{
    compile_workflow(REPEAT_SOURCE_WITH_TRAILING_SET.as_bytes())
        .map_err(|e| format!("compile failed: {e:?}").into())
}

fn find_trailing_set_77(workflow: &CompiledWorkflow) -> Option<StepIdx> {
    let parts = workflow.to_parts();
    for node in &parts.nodes {
        if let CompiledNodeKind::SetConst { value } = &node.kind {
            if workflow.constant(*value) == Some(&vb_core::ConstValue::I64(77)) {
                return Some(node.id);
            }
        }
    }
    None
}

fn find_set_42(workflow: &CompiledWorkflow) -> Option<StepIdx> {
    let parts = workflow.to_parts();
    for node in &parts.nodes {
        if let CompiledNodeKind::SetConst { value } = &node.kind {
            if workflow.constant(*value) == Some(&vb_core::ConstValue::I64(42)) {
                return Some(node.id);
            }
        }
    }
    None
}

#[test]
fn test_implicit_counter_writers() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Keep the alias probe structurally valid under distinct Reduce targets.
    let source = REPEAT_SOURCE_WITH_TRAILING_SET.replacen(
        "  - id: done\n",
        "  - id: counter_probe_body\n    set:\n      output: counter_probe_value\n      value: \"88\"\n  - id: done\n",
        1,
    );
    let workflow = compile_workflow(source.as_bytes())
        .map_err(|error| format!("compile implicit writer fixture: {error:?}"))?;
    let (owner, _body, counter, _body_output) =
        find_repeat_slots(&workflow).ok_or("missing repeat slots")?;
    let trailing_writer = find_trailing_set_77(&workflow).ok_or("missing trailing set 77")?;

    let parts = workflow.to_parts();
    let writer_node = parts
        .nodes
        .iter()
        .find(|n| n.id == trailing_writer)
        .ok_or("missing writer node")?;
    assert_ne!(writer_node.output, NodeOutput::Slot(counter));

    let target = writer_node
        .routing
        .next
        .step()
        .ok_or("missing forward Finish")?;
    let done_target = parts
        .nodes
        .iter()
        .find(|node| node.id == target)
        .and_then(|node| node.routing.next.step())
        .ok_or("missing distinct forward Finish")?;
    assert_ne!(target, done_target);
    let private = writer_node.output.slot().ok_or("missing private output")?;
    let initial = match &writer_node.kind {
        CompiledNodeKind::SetConst { value } => *value,
        _ => return Err("writer is not SetConst".into()),
    };

    let test_cases = vec![
        (
            CompiledNodeKind::ForEachStart {
                input: private,
                item_slot: counter,
                limit: 1.into(),
                body: target,
                done: target,
            },
            "ForEachStart",
        ),
        (
            CompiledNodeKind::ForEachNext {
                iterator_slot: counter,
                body: target,
                done: done_target,
            },
            "ForEachNext",
        ),
        (
            CompiledNodeKind::TogetherBranch {
                branch: 0.into(),
                entry: target,
                join: target,
                accumulator: counter,
            },
            "TogetherBranch",
        ),
        (
            CompiledNodeKind::CollectNext {
                collector_slot: counter,
                body: target,
                done: target,
            },
            "CollectNext",
        ),
        (
            CompiledNodeKind::ReduceStart {
                limit: 65_535,
                input: counter,
                accumulator: private,
                initial,
                body: target,
                done: done_target,
            },
            "ReduceStart_input_counter",
        ),
        (
            CompiledNodeKind::ReduceStart {
                limit: 65_535,
                input: private,
                accumulator: counter,
                initial,
                body: target,
                done: done_target,
            },
            "ReduceStart_accum_counter",
        ),
        (
            CompiledNodeKind::ReduceNext {
                iterator_slot: counter,
                accumulator: private,
                body: target,
                done: done_target,
            },
            "ReduceNext",
        ),
    ];

    for (kind, _desc) in test_cases {
        let mut parts = workflow.to_parts();
        let writer_node = parts
            .nodes
            .iter_mut()
            .find(|n| n.id == trailing_writer)
            .ok_or("missing writer node")?;
        writer_node.kind = kind;
        let result = CompiledWorkflow::try_from_parts(parts);
        expect_repeat_counter_foreign_write(result, owner, trailing_writer, counter)?;
    }

    Ok(())
}

#[test]
fn test_explicit_reservation_before_owner() -> Result<(), Box<dyn std::error::Error + Send + Sync>>
{
    let workflow = compile_with_trailing_set()?;
    let (owner, _body, counter, _body_output) =
        find_repeat_slots(&workflow).ok_or("missing repeat slots")?;
    let set_42 = find_set_42(&workflow).ok_or("missing set 42")?;

    let mut parts = workflow.to_parts();
    let writer_node = parts
        .nodes
        .iter_mut()
        .find(|n| n.id == set_42)
        .ok_or("missing writer node")?;
    writer_node.output = NodeOutput::Slot(counter);
    let result = CompiledWorkflow::try_from_parts(parts);
    expect_repeat_counter_foreign_write(result, owner, set_42, counter)?;

    Ok(())
}

#[test]
fn test_explicit_reservation_after_owner() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let workflow = compile_with_trailing_set()?;
    let (owner, _body, counter, _body_output) =
        find_repeat_slots(&workflow).ok_or("missing repeat slots")?;
    let trailing_writer = find_trailing_set_77(&workflow).ok_or("missing trailing set 77")?;

    let mut parts = workflow.to_parts();
    let writer_node = parts
        .nodes
        .iter_mut()
        .find(|n| n.id == trailing_writer)
        .ok_or("missing writer node")?;
    writer_node.output = NodeOutput::Slot(counter);
    let result = CompiledWorkflow::try_from_parts(parts);
    expect_repeat_counter_foreign_write(result, owner, trailing_writer, counter)?;

    Ok(())
}

/// Malformed IR constructor probes for conservative global counter reservation.
#[test]
fn test_collect_start_foreign_write() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let workflow = compile_with_trailing_set()?;
    let (owner, _body, counter, _body_output) =
        find_repeat_slots(&workflow).ok_or("missing repeat slots")?;
    let trailing_writer = find_trailing_set_77(&workflow).ok_or("missing trailing set 77")?;

    let mut parts = workflow.to_parts();
    let writer_node = parts
        .nodes
        .iter_mut()
        .find(|n| n.id == trailing_writer)
        .ok_or("missing writer node")?;
    writer_node.output = NodeOutput::Discard;
    let target = writer_node
        .routing
        .next
        .step()
        .ok_or("missing forward target")?;
    writer_node.kind = CompiledNodeKind::CollectStart {
        source: counter,
        limit: 1.into(),
        page_size: 1,
        body: target,
        done: target,
    };
    let result = CompiledWorkflow::try_from_parts(parts);
    expect_repeat_counter_foreign_write(result, owner, trailing_writer, counter)?;

    Ok(())
}

#[test]
fn test_together_join_foreign_write() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let workflow = compile_with_trailing_set()?;
    let (owner, _body, counter, _body_output) =
        find_repeat_slots(&workflow).ok_or("missing repeat slots")?;
    let trailing_writer = find_trailing_set_77(&workflow).ok_or("missing trailing set 77")?;

    let mut parts = workflow.to_parts();
    let writer_node = parts
        .nodes
        .iter_mut()
        .find(|n| n.id == trailing_writer)
        .ok_or("missing writer node")?;
    writer_node.kind = CompiledNodeKind::TogetherJoin {
        branch_count: 1.into(),
        accumulator: counter,
    };
    let result = CompiledWorkflow::try_from_parts(parts);
    expect_repeat_counter_foreign_write(result, owner, trailing_writer, counter)?;

    Ok(())
}

/// MALFORMED-IR constructor test: a second RepeatStart claims the existing
/// counter slot, giving one slot two owners.
/// Not reachable from canonical source; validates the duplicate-owner guard.
#[test]
fn repeat_two_owners_share_counter_slot() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let baseline = compile_with_trailing_set()?;
    let (owner, _body, counter_slot, _body_output) =
        find_repeat_slots(&baseline).ok_or("could not find repeat slots")?;
    let (_check, done_id) = find_check_and_done(&baseline).ok_or("check/done not found")?;
    let trailing_writer = find_trailing_set_77(&baseline).ok_or("missing trailing set 77")?;

    let mut parts = baseline.to_parts();
    let writer_node = parts
        .nodes
        .iter_mut()
        .find(|n| n.id == trailing_writer)
        .ok_or("missing writer node")?;
    writer_node.output = NodeOutput::Slot(counter_slot);
    writer_node.kind = CompiledNodeKind::RepeatStart {
        max_attempts: 3.into(),
        body: done_id,
        done: done_id,
    };

    let result = CompiledWorkflow::try_from_parts(parts);
    expect_repeat_counter_foreign_write(result, owner, trailing_writer, counter_slot)
}

/// Malformed-IR region escape/reentry probe; not canonical-source acceptance.
#[test]
fn malformed_ir_loop_rearm_region_crossing_edge()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let workflow = compile_with_trailing_set()?;

    let (_owner, body, _counter, _private_body_output) =
        find_repeat_slots(&workflow).ok_or("repeat slots not found")?;
    let (check, _final_finish) = find_check_and_done(&workflow).ok_or("check/done not found")?;
    let done = workflow
        .to_parts()
        .nodes
        .iter()
        .find_map(|node| match &node.kind {
            CompiledNodeKind::RepeatCheck { done, .. } if node.id == check => Some(*done),
            _ => None,
        })
        .ok_or("missing loop exit")?;
    let trailing = find_trailing_set_77(&workflow).ok_or("trailing set not found")?;

    let mut parts = workflow.to_parts();
    let escape = parts
        .nodes
        .iter()
        .find_map(|node| {
            (node.id > body
                && matches!(node.kind, CompiledNodeKind::Copy { .. })
                && node.routing.next.step() == Some(check))
            .then_some(node.id)
        })
        .ok_or("missing body result exit")?;

    let target_finish = parts
        .nodes
        .iter()
        .find(|node| node.id == trailing)
        .and_then(|node| node.routing.next.step())
        .ok_or("missing trailing continuation")?;

    for node in &mut parts.nodes {
        if node.id == escape {
            node.kind = CompiledNodeKind::Jump { target: trailing };
            node.routing.next = NodeContinuation::End;
            node.output = NodeOutput::Discard;
        } else if node.id == trailing {
            node.kind = CompiledNodeKind::Jump { target: check };
            node.routing.next = NodeContinuation::End;
            node.output = NodeOutput::Discard;
        } else if node.id == done {
            node.routing.next = NodeContinuation::Step(target_finish);
        }
    }

    let result = CompiledWorkflow::try_from_parts(parts);
    assert!(
        matches!(
            &result,
            Err(vb_core::WorkflowError::BackwardEdge { from, to })
                if *from == trailing && *to == check
        ),
        "expected BackwardEdge from trailing to check, got {result:?}"
    );

    Ok(())
}

/// Forward Jump targeting original next: constructor Ok.
#[test]
fn test_jump_forward_target_ok() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let workflow = compile_with_trailing_set()?;
    let trailing = find_trailing_set_77(&workflow).ok_or("trailing set not found")?;

    let mut parts = workflow.to_parts();
    let writer_node = parts
        .nodes
        .iter_mut()
        .find(|n| n.id == trailing)
        .ok_or("missing writer node")?;
    let target = writer_node
        .routing
        .next
        .step()
        .ok_or("missing forward target")?;
    writer_node.kind = CompiledNodeKind::Jump { target };
    writer_node.output = NodeOutput::Discard;

    let result = CompiledWorkflow::try_from_parts(parts);
    assert!(
        result.is_ok(),
        "expected Ok for forward Jump, got {result:?}"
    );

    Ok(())
}

/// Self Jump: exact BackwardEdge from trailing to trailing.
#[test]
fn test_jump_self_backward_edge() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let workflow = compile_with_trailing_set()?;
    let trailing = find_trailing_set_77(&workflow).ok_or("trailing set not found")?;

    let mut parts = workflow.to_parts();
    let writer_node = parts
        .nodes
        .iter_mut()
        .find(|n| n.id == trailing)
        .ok_or("missing writer node")?;
    writer_node.kind = CompiledNodeKind::Jump { target: trailing };
    writer_node.output = NodeOutput::Discard;

    let result = CompiledWorkflow::try_from_parts(parts);
    assert!(
        matches!(
            &result,
            Err(vb_core::WorkflowError::BackwardEdge { from, to })
                if *from == trailing && *to == trailing
        ),
        "expected BackwardEdge from trailing to trailing, got {result:?}"
    );

    Ok(())
}
