//! VB-103: source integers must be initialized before use, never supplied by callers.
use vb_compile::compile_workflow;
use vb_core::workflow::NodeContinuation;
use vb_core::{
    ActionId, CompiledNode, CompiledNodeKind, CompiledWorkflow, ConstValue, SlotIdx, StepIdx,
};

fn plan(step: &str) -> Result<CompiledWorkflow, String> {
    let source = format!(
        "version: velvet-ballistics/v1\nname: numeric\nwhen: {{manual: {{}}}}\nsteps:\n  - id: probe\n    {step}\n  - id: done\n    finish: {{result: 0}}\n"
    );
    let workflow = compile_workflow(source.as_bytes()).map_err(|e| format!("{step}: {e:?}"))?;
    assert!(workflow.input_slots().is_empty(), "{step}");
    Ok(workflow)
}

fn node(plan: &CompiledWorkflow, index: u16) -> Result<&CompiledNode, String> {
    plan.node(StepIdx::new(index))
        .ok_or_else(|| format!("missing node {index}"))
}

fn literal(plan: &CompiledWorkflow, index: u16, expected: i64) -> Result<SlotIdx, String> {
    let init = node(plan, index)?;
    let CompiledNodeKind::SetConst { value } = &init.kind else {
        return Err(format!("expected literal initializer, got {init:?}"));
    };
    assert_eq!(plan.constant(*value), Some(&ConstValue::I64(expected)));
    let next = index.checked_add(1).ok_or("index overflow")?;
    assert_eq!(
        init.routing.next,
        NodeContinuation::Step(StepIdx::new(next))
    );
    init.output
        .slot()
        .ok_or_else(|| "initializer missing output".into())
}

#[test]
fn run_and_do_read_the_literal_not_the_positional_output() -> Result<(), String> {
    for name in ["run", "do"] {
        for number in [0, -1, 65536, i64::MIN, i64::MAX] {
            for token in [number.to_string(), format!("'{number}'")] {
                let workflow = plan(&format!("{name}: {{action: '7', input: {token}}}"))?;
                let slot = literal(&workflow, 0, number)?;
                let call = node(&workflow, 1)?;
                let CompiledNodeKind::Do { action, input } = &call.kind else {
                    return Err(format!("expected Do: {call:?}"));
                };
                assert_eq!(*action, ActionId::new(7));
                assert_eq!(*input, slot);
                assert_eq!(call.output.slot(), Some(SlotIdx::new(0)));
                assert_ne!(slot, SlotIdx::new(0));
            }
        }
    }
    Ok(())
}

#[test]
fn wait_timeout_reads_initialized_deadline() -> Result<(), String> {
    for token in ["65536", "'65536'"] {
        let workflow = plan(&format!("wait: {{timeout: {token}}}"))?;
        let slot = literal(&workflow, 0, 65536)?;
        let CompiledNodeKind::WaitUntil { deadline_slot } = &node(&workflow, 1)?.kind else {
            return Err("missing WaitUntil".into());
        };
        assert_eq!(*deadline_slot, slot);
    }
    Ok(())
}

#[test]
fn wait_event_and_ask_read_distinct_value_and_timeout_initializers() -> Result<(), String> {
    for (name, field) in [("wait", "event"), ("ask", "prompt")] {
        for (value, timeout) in [("'-1'", "65536"), ("-1", "'65536'")] {
            let workflow = plan(&format!("{name}: {{{field}: {value}, timeout: {timeout}}}"))?;
            let first = literal(&workflow, 0, -1)?;
            let second = literal(&workflow, 1, 65536)?;
            assert_ne!(first, second);
            let consumer = node(&workflow, 2)?;
            let (operand, timer) = match (name, &consumer.kind) {
                (
                    "wait",
                    CompiledNodeKind::WaitEvent {
                        event,
                        timeout_slot,
                    },
                ) => (*event, timeout_slot.slot()),
                (
                    "ask",
                    CompiledNodeKind::Ask {
                        prompt,
                        timeout_slot,
                    },
                ) => (*prompt, timeout_slot.slot()),
                _ => return Err(format!("expected {name}: {consumer:?}")),
            };
            assert_eq!(operand, first);
            assert_eq!(timer, Some(second));
        }
    }
    Ok(())
}
