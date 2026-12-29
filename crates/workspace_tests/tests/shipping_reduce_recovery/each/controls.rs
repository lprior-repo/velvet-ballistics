#![forbid(unsafe_code)]

use super::{NESTED_SOURCE, TestResult, bind, compile, run};
use vb_core::{
    ActionContract, ActionId, CapabilitySet, CompiledNodeKind, SlotValue, StepBudget, Taint,
};
use vb_runtime::engine::{EvidenceCollector, RetryPolicy, RuntimeSignal, drive_deterministic_full};
use vb_runtime::primitives::collect::CollectStates;
use velvet_ballistics_workspace_tests::try_assert_eq;

fn nested(prefix: &str) -> String {
    let add = "              - id: inner_add";
    NESTED_SOURCE.replace(add, &format!("{prefix}\n{add}"))
}

const ROUTE: &str = r#"              - id: route
                choose:
                  branches:
                    - when: '$inner_price > $outer_price'
                      steps:
                        - id: observe
                          do: {action: '0', input: '$outer_price'}
                  otherwise: inner_add"#;

fn contract() -> TestResult<ActionContract> {
    Ok(ActionContract {
        id: ActionId::new(0),
        name: vb_core::action::ActionName::new("observe")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 128,
        max_output_bytes: 128,
        timeout_ms: 1000,
        idempotency: vb_core::Idempotency::DeterministicPure,
        side_effect: vb_core::SideEffect::None,
        retry_safety: vb_core::RetrySafety::Safe,
        required_capabilities: Box::from([]),
    })
}

fn observed(source: &str) -> TestResult<SlotValue> {
    let plan = compile(source)?;
    let items = plan.input_slots().first().ok_or("missing items")?.slot;
    let values = [SlotValue::I64(2), SlotValue::I64(5)];
    let (mut frame, mut store, _) = bind(&plan, items, &values, Taint::Clean, &[])?;
    let signal = drive_deterministic_full(
        &plan,
        &mut frame,
        &mut StepBudget::new(128),
        &mut store,
        &[contract()?],
        RetryPolicy::NEVER,
        &mut EvidenceCollector::new(),
        &mut CollectStates::new(),
        &CapabilitySet::empty(),
        1,
    )?;
    let RuntimeSignal::AwaitingAction(ticket) = signal else {
        return Err(format!("expected nested action, got {signal:?}").into());
    };
    let node = plan.node(ticket.step).ok_or("action missing")?;
    let CompiledNodeKind::Do { input, .. } = node.kind else {
        return Err("expected do".into());
    };
    Ok(*frame.read_slot(input)?)
}

#[test]
fn choose_compares_both_items_and_do_reads_the_selected_scope() -> TestResult {
    // Only the second inner iteration of the first outer iteration matches.
    let source = nested(ROUTE);
    try_assert_eq!(observed(&source)?, SlotValue::I64(2))?;
    let inner = source.replace("input: '$outer_price'", "input: '$inner_price'");
    try_assert_eq!(observed(&inner)?, SlotValue::I64(5))?;
    Ok(())
}

#[test]
fn nested_error_handler_reads_both_items_after_failure() -> TestResult {
    // The failing step must jump over an unregistered action to the handler.
    let source = nested(
        r#"              - id: fail
                on_error: {handler: inner_add}
                set: {output: quotient, value: '1 / ($inner_price - $inner_price)'}
              - id: unexpected
                do: {action: '0', input: '$inner_price'}"#,
    )
    .replace(
        "$inner_total + $inner_price",
        "$inner_total + $outer_price * $inner_price",
    );
    let (value, taint) = run(&source, &[2, 5], &[Taint::Clean, Taint::Secret])?;
    try_assert_eq!(value, SlotValue::I64(56))?;
    try_assert_eq!(taint, Taint::Secret)?;
    Ok(())
}

#[test]
fn each_rejects_canonical_primitive_names_in_nested_scopes() -> TestResult {
    for keyword in ["reduce", "together", "choose", "do", "on_error"] {
        let source = NESTED_SOURCE.replace("inner_price", keyword);
        let errors = vb_compile::compile_workflow(source.as_bytes())
            .err()
            .ok_or("reserved item binding accepted")?;
        velvet_ballistics_workspace_tests::ensure!(errors.0.iter().any(|error| matches!(error,
            vb_compile::CompileError::InvalidName { field: "reduce.each", value } if value.as_ref() == keyword
        )))?;
    }
    Ok(())
}
