//! VB-103: source integers must be initialized before use, never supplied by callers.
use vb_compile::compile_workflow;
use vb_core::workflow::NodeContinuation;
use vb_core::{
    ActionId, CompiledNode, CompiledNodeKind, CompiledWorkflow, ConstValue, SlotIdx, StepIdx,
};

fn expect_equal<T: PartialEq + std::fmt::Debug>(actual: T, expected: T) -> Result<(), String> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!("expected {expected:?}, got {actual:?}"))
    }
}

fn expect_distinct<T: PartialEq + std::fmt::Debug>(left: T, right: T) -> Result<(), String> {
    if left == right {
        Err(format!("unexpected slot alias: {left:?}"))
    } else {
        Ok(())
    }
}

fn plan(step: &str) -> Result<CompiledWorkflow, String> {
    let source = format!(
        "version: velvet-ballistics/v1\nname: numeric\nwhen: {{manual: {{}}}}\nsteps:\n  - id: probe\n    {step}\n  - id: done\n    finish: {{result: 0}}\n"
    );
    let workflow = compile_workflow(source.as_bytes()).map_err(|e| format!("{step}: {e:?}"))?;
    if !workflow.input_slots().is_empty() {
        return Err(format!("unexpected input slots for {step}"));
    }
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
    expect_equal(plan.constant(*value), Some(&ConstValue::I64(expected)))?;
    let next = index.checked_add(1).ok_or("index overflow")?;
    expect_equal(
        init.routing.next,
        NodeContinuation::Step(StepIdx::new(next)),
    )?;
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
                expect_equal(*action, ActionId::new(7))?;
                expect_equal(*input, slot)?;
                expect_equal(call.output.slot(), Some(SlotIdx::new(0)))?;
                expect_distinct(slot, SlotIdx::new(0))?;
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
        expect_equal(*deadline_slot, slot)?;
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
            expect_distinct(first, second)?;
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
            expect_equal(operand, first)?;
            expect_equal(timer, Some(second))?;
        }
    }
    Ok(())
}

fn with_plan(step: &str) -> Result<CompiledWorkflow, String> {
    let source = format!(
        "version: velvet-ballistics/v1\nname: restart_action\nwhen: {{manual: {{}}}}\nsteps:\n  - id: invoke\n    {step}\n  - id: done\n    finish: {{result: '$step.invoke'}}\n"
    );
    compile_workflow(source.as_bytes()).map_err(|e| format!("{step}: {e:?}"))
}

fn assert_with_binding(workflow: &CompiledWorkflow, producer: u16) -> Result<(), String> {
    if !workflow.input_slots().is_empty() {
        return Err("with binding created unexpected input slots".into());
    }
    let slot = node(workflow, producer)?
        .output
        .slot()
        .ok_or("missing with output")?;
    let call = node(workflow, producer.checked_add(1).ok_or("overflow")?)?;
    let CompiledNodeKind::Do { input, action } = &call.kind else {
        return Err(format!("missing Do: {call:?}"));
    };
    expect_equal(*action, ActionId::new(0))?;
    expect_equal(*input, slot)?;
    expect_distinct(call.output.slot(), Some(slot))?;
    Ok(())
}

#[test]
fn action_with_integer_uses_its_emitted_slot() -> Result<(), String> {
    for step in [
        "do: {action: '0', with: 7}",
        "run: {action: '0'}\n    with: 7",
    ] {
        let workflow = with_plan(step)?;
        literal(&workflow, 0, 7)?;
        assert_with_binding(&workflow, 0)?;
    }
    Ok(())
}

#[test]
fn action_with_object_consumes_the_object_not_a_numeric_literal() -> Result<(), String> {
    let workflow = with_plan("do: {action: '0', with: {message: hello, enabled: true}}")?;
    let CompiledNodeKind::BuildObject { fields } = &node(&workflow, 2)?.kind else {
        return Err("missing object".into());
    };
    expect_equal(fields.len(), 2)?;
    assert_with_binding(&workflow, 2)
}

#[test]
fn with_text_cannot_alias_a_prelude_key_matching_the_emitted_slot() -> Result<(), String> {
    // Slot 0 is the action output, slot 1 holds the deadline, slot 2 holds text.
    let workflow =
        with_plan("do: {action: '0', with: hello}\n  - id: pause\n    wait: {timeout: 2}")?;
    let deadline = literal(&workflow, 0, 2)?;
    let text = node(&workflow, 1)?;
    let CompiledNodeKind::SetConst { value } = &text.kind else {
        return Err("missing text initializer".into());
    };
    let Some(ConstValue::Symbol(symbol)) = workflow.constant(*value) else {
        return Err("missing symbol".into());
    };
    expect_equal(
        workflow.source_metadata().and_then(|m| m.symbol(*symbol)),
        Some("hello"),
    )?;
    expect_distinct(text.output.slot(), Some(deadline))?;
    assert_with_binding(&workflow, 1)
}

#[test]
fn nested_action_uses_its_local_with_value() -> Result<(), String> {
    let workflow =
        plan("repeat: {max_attempts: 2, steps: [{id: nested, do: {action: '0', with: 7}}]}")?;
    literal(&workflow, 1, 7)?;
    assert_with_binding(&workflow, 1)
}

#[test]
fn action_with_list_routes_payload_construction_like_the_call() -> Result<(), String> {
    use vb_core::workflow::ErrorRouting;
    for handled in [true, false] {
        let route = if handled {
            "on_error: {handler: rescue}\n    "
        } else {
            ""
        };
        let workflow = plan(&format!(
            "{route}do: {{action: '0', with: {{values: [3, 5]}}}}\n  - id: rescue\n    set: {{output: rescue, value: '7'}}"
        ))?;
        let values = [literal(&workflow, 0, 3)?, literal(&workflow, 1, 5)?];
        let list = node(&workflow, 2)?;
        let CompiledNodeKind::BuildList { items } = &list.kind else {
            return Err("missing list".into());
        };
        expect_equal(items.as_ref(), values.as_slice())?;
        let CompiledNodeKind::BuildObject { fields } = &node(&workflow, 3)?.kind else {
            return Err("missing payload".into());
        };
        let [(_, input)] = &fields[..] else {
            return Err("expected one payload field".into());
        };
        expect_equal(list.output.slot(), Some(*input))?;
        assert_with_binding(&workflow, 3)?;
        literal(&workflow, 5, 7)?;
        let expected = if handled {
            ErrorRouting::Handler {
                handler: StepIdx::new(5),
                error_slot: None,
            }
        } else {
            ErrorRouting::None
        };
        for index in 0..=4 {
            expect_equal(node(&workflow, index)?.routing.error, expected)?;
        }
    }
    Ok(())
}
