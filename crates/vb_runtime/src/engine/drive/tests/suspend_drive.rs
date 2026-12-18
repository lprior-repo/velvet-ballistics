#![forbid(unsafe_code)]

use super::common::{cn, fin, mkr, mkwfc};
use crate::engine::drive::drive_deterministic_full;
use crate::engine::types::{
    EvidenceCollector, EvidenceEvent, RetryPolicy, RuntimeEngineError as Failure, RuntimeSignal,
};
use crate::primitives::collect::CollectStates;
use vb_core::action::{
    ActionContract, ActionError, ActionName, Idempotency, RetrySafety, SideEffect,
};
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::engine::StepBudget;
use vb_core::errors::CoreError;
use vb_core::ids::{ActionId, SlotIdx, StepIdx};
use vb_core::value::{SlotValue, Taint};
use vb_core::value_store::ValueStore;
use vb_core::workflow::{CompiledNodeKind as K, Deadline, ErrorSink};

fn slot(raw: u16) -> SlotIdx {
    SlotIdx::new(raw)
}

fn contract(id: u16, required: bool) -> Result<ActionContract, String> {
    Ok(ActionContract {
        id: ActionId::new(id),
        name: ActionName::new("suspend-drive").map_err(|error| error.to_string())?,
        input_slot_count: 1,
        output_slot_count: 0,
        max_input_bytes: 128,
        max_output_bytes: 0,
        timeout_ms: 1000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: if required {
            Box::from([Capability::new("suspend.drive".into(), ActionId::new(1))])
        } else {
            Box::new([])
        },
    })
}

fn contracts() -> Result<Vec<ActionContract>, String> {
    Ok(vec![contract(0, false)?, contract(1, true)?])
}

fn contracts_without_action() -> Result<Vec<ActionContract>, String> {
    Ok(vec![contract(0, false)?])
}

fn grants(enabled: bool) -> CapabilitySet {
    if enabled {
        CapabilitySet::from_grants(Box::from([Capability::new(
            "suspend.drive".into(),
            ActionId::new(1),
        )]))
    } else {
        CapabilitySet::empty()
    }
}

fn event_codes(events: &[EvidenceEvent]) -> Result<String, String> {
    events
        .iter()
        .map(|event| match event {
            EvidenceEvent::StepStarted { step } => Ok(format!("StepStarted({})", step.get())),
            EvidenceEvent::StepSucceeded { step, output } => Ok(format!(
                "StepSucceeded({},{})",
                step.get(),
                output.map_or_else(|| "None".into(), |s| format!("Some({})", s.get()))
            )),
            EvidenceEvent::StepFailed { step } => Ok(format!("StepFailed({})", step.get())),
            EvidenceEvent::SlotWritten {
                slot,
                value,
                taint,
                extra,
            } if extra.is_none() => Ok(format!("SlotWritten({},{value:?},{taint:?})", slot.get())),
            other => Err(format!("unexpected evidence event: {other:?}")),
        })
        .collect::<Result<Vec<_>, _>>()
        .map(|items| {
            if items.is_empty() {
                "-".into()
            } else {
                items.join(",")
            }
        })
}

fn slot_value(run: &vb_core::RunFrame, raw: u16) -> Result<String, String> {
    match run.read_slot(slot(raw)) {
        Ok(SlotValue::I64(value)) => Ok(format!("I64:{value}")),
        Ok(SlotValue::F64(value)) => Ok(format!("F64:{value}")),
        Ok(SlotValue::Bool(value)) => Ok(format!("Bool:{value}")),
        Ok(value) => Ok(value.type_name().into()),
        Err(vb_core::CoreError::SlotUninitialized { .. }) => Ok("U".into()),
        Err(error) => Err(format!("{error}")),
    }
}

fn slot_taint(run: &vb_core::RunFrame, raw: u16) -> Result<String, String> {
    match run.read_taint(slot(raw)) {
        Ok(Taint::Clean) => Ok("Clean".into()),
        Ok(Taint::Secret) => Ok("Secret".into()),
        Ok(Taint::DerivedFromSecret) => Ok("Derived".into()),
        Ok(other) => Err(format!("unexpected taint {other:?}")),
        Err(vb_core::CoreError::SlotUninitialized { .. }) => Ok("-".into()),
        Err(error) => Err(format!("{error}")),
    }
}

fn status(run: &vb_core::RunFrame) -> Result<&'static str, String> {
    match run.step_state(StepIdx::ZERO).map_err(|e| format!("{e}"))? {
        vb_core::StepState::Pending => Ok("Pending"),
        vb_core::StepState::Running => Ok("Running"),
        vb_core::StepState::Waiting => Ok("Waiting"),
        vb_core::StepState::Asking => Ok("Asking"),
        vb_core::StepState::Succeeded => Ok("Succeeded"),
        vb_core::StepState::Failed => Ok("Failed"),
        state => Err(format!("unexpected state {state:?}")),
    }
}

fn initialize(
    run: &mut vb_core::RunFrame,
    index: u16,
    value: &str,
    taint: &str,
) -> Result<(), String> {
    let value = match value {
        "U" => return Ok(()),
        "I64:5" => SlotValue::I64(5),
        "I64:4" => SlotValue::I64(4),
        "I64:0" => SlotValue::I64(0),
        "I64:1" => SlotValue::I64(1),
        "I64:2" => SlotValue::I64(2),
        "I64:3" => SlotValue::I64(3),
        "I64:-1" => SlotValue::I64(-1),
        "I64:65535" => SlotValue::I64(65535),
        "I64:65536" => SlotValue::I64(65536),
        "F64:1.5" => {
            SlotValue::F64(vb_core::value::FiniteF64::new(1.5).map_err(|e| format!("{e}"))?)
        }
        "Bool:true" => SlotValue::Bool(true),
        other => return Err(format!("unknown fixture value {other}")),
    };
    let taint = match taint {
        "Clean" => Taint::Clean,
        "Secret" => Taint::Secret,
        other => return Err(format!("unknown fixture taint {other}")),
    };
    run.write_slot_with_taint(slot(index), value, taint)
        .map_err(|e| format!("{e}"))
}

fn refusal(error: Failure) -> Result<&'static str, String> {
    match error {
        Failure::Action(ActionError::UnknownAction { action }) if action.get() == 1 => {
            Ok("Unknown1")
        }
        Failure::Action(ActionError::UnknownAction { action }) if action.get() == 2 => {
            Ok("Unknown2")
        }
        Failure::Core(CoreError::CapabilityDenied { action, .. }) if action.get() == 1 => {
            Ok("Denied")
        }
        Failure::TaintViolation {
            step: StepIdx::ZERO,
        } => Ok("Taint"),
        Failure::Core(CoreError::SlotUninitialized {
            slot: SlotIdx::ZERO,
        }) => Ok("Missing0"),
        Failure::Core(CoreError::SlotUninitialized { slot }) if slot.get() == 1 => Ok("Missing1"),
        Failure::Core(CoreError::TypeMismatch {
            expected,
            found: "boolean",
        }) => Ok(expected),
        Failure::Core(CoreError::TypeMismatch {
            expected: "non-negative u16 attempt count",
            found: "out-of-range i64",
        }) => Ok("Range"),
        Failure::Core(CoreError::InternalInvariantViolation { reason })
            if reason == vb_core::errors::InvariantKind::from("retry_attempt_overflow") =>
        {
            Ok("Overflow")
        }
        other => Err(format!("unexpected suspension error: {other:?}")),
    }
}

fn run_case(case: &str, inputs: [&str; 4], units: u64) -> Result<String, String> {
    let timeout_slot =
        if case.contains("timeout_") || matches!(case, "ask_success" | "wait_event_success") {
            Deadline::Slot(slot(1))
        } else {
            Deadline::Unset
        };
    let (kind, node) = if case.starts_with("ask_resume_") {
        (
            "AskResume",
            cn(0, Some(2), Some(1), K::AskResume { answer: slot(0) }),
        )
    } else if case.starts_with("ask_") {
        (
            "Ask",
            cn(
                0,
                Some(2),
                Some(1),
                K::Ask {
                    prompt: slot(0),
                    timeout_slot,
                },
            ),
        )
    } else if case.starts_with("do_") {
        let action = ActionId::new(if case == "do_unknown_contract" { 2 } else { 1 });
        (
            "Do",
            cn(
                0,
                Some(2),
                Some(1),
                K::Do {
                    action,
                    input: slot(0),
                },
            ),
        )
    } else if case.starts_with("wait_until_") {
        (
            "WaitUntil",
            cn(
                0,
                None,
                Some(1),
                K::WaitUntil {
                    deadline_slot: slot(0),
                },
            ),
        )
    } else if case.starts_with("wait_event_") {
        (
            "WaitEvent",
            cn(
                0,
                None,
                Some(1),
                K::WaitEvent {
                    event: slot(0),
                    timeout_slot,
                },
            ),
        )
    } else if case.starts_with("retry_check_") {
        (
            "RetryCheck",
            cn(
                0,
                None,
                None,
                K::RetryCheck {
                    policy_slot: slot(0),
                    body: StepIdx::new(1),
                    exhausted: StepIdx::new(2),
                },
            ),
        )
    } else if case.starts_with("error_handler_") {
        (
            "ErrorHandler",
            cn(
                0,
                None,
                None,
                K::ErrorHandler {
                    body: StepIdx::new(1),
                    handler: StepIdx::new(2),
                    error_slot: ErrorSink::Discard,
                },
            ),
        )
    } else {
        return Err(format!("unknown case {case}"));
    };
    let contracts = match case {
        "do_missing_contract" => contracts_without_action()?,
        _ if kind == "Do" => contracts()?,
        _ => vec![],
    };
    let caps = grants(kind == "Do" && case != "do_capability_denied");
    let next = if kind == "Ask" {
        cn(1, None, Some(2), K::AskResume { answer: slot(2) })
    } else {
        cn(1, None, Some(2), K::Nop)
    };
    let result = if matches!(kind, "Ask" | "AskResume" | "Do") {
        2
    } else {
        0
    };
    let plan = mkwfc(vec![node, next, fin(2, result)], 3, vec![], &[0, 1])?;
    let mut run = mkr(3, 3)?;
    let [a, ta, b, tb] = inputs;
    initialize(&mut run, 0, a, ta)?;
    initialize(&mut run, 1, b, tb)?;
    let pre_pc = run.pc();
    let pre_executed = run.executed();
    let input0 = slot_value(&run, 0)?;
    let input_taint0 = slot_taint(&run, 0)?;
    let input1 = slot_value(&run, 1)?;
    let input_taint1 = slot_taint(&run, 1)?;
    let mut budget = StepBudget::new(units);
    let mut evidence = EvidenceCollector::new();
    let mut store = ValueStore::new();
    let mut collect = CollectStates::new();
    let drive_result = drive_deterministic_full(
        &plan,
        &mut run,
        &mut budget,
        &mut store,
        &contracts,
        RetryPolicy {
            max_attempts: 3,
            base_delay_ms: 0,
            exponential_backoff: false,
        },
        &mut evidence,
        &mut collect,
        &caps,
        7,
    );
    let (signal, ticket) = match drive_result {
        Ok(RuntimeSignal::AwaitingAction(ticket)) => (
            "AwaitingAction",
            format!(
                "run={},step={},seq={},action={},run_attempt={},attempt={},key={},capacity={},fence={}",
                ticket.run.get(),
                ticket.step.get(),
                ticket.seq.get(),
                ticket.action.get(),
                ticket.run_attempt,
                ticket.attempt,
                ticket.idempotency_key,
                ticket.capacity,
                ticket.fencing_token
            ),
        ),
        Ok(RuntimeSignal::AwaitingWait) => ("AwaitingWait", "-".into()),
        Ok(RuntimeSignal::AwaitingAsk) => ("AwaitingAsk", "-".into()),
        Ok(RuntimeSignal::StepBudgetExhausted) => ("StepBudgetExhausted", "-".into()),
        Ok(other) => return Err(format!("unexpected signal {other:?} in {case}")),
        Err(error) => (refusal(error)?, "-".into()),
    };
    let events = event_codes(&evidence.drain())?;
    if slot_value(&run, 1)? != input1
        || slot_taint(&run, 1)? != input_taint1
        || run
            .states_snapshot()
            .iter()
            .skip(1)
            .any(|s| *s != vb_core::StepState::Pending)
    {
        return Err(format!("unrelated state changed: {case}"));
    }
    let output0 = slot_value(&run, 0)?;
    let output_taint0 = slot_taint(&run, 0)?;
    let output2 = slot_value(&run, 2)?;
    let output_taint2 = slot_taint(&run, 2)?;
    Ok(vec![
        kind.into(),
        case.into(),
        units.to_string(),
        pre_pc.get().to_string(),
        pre_executed.to_string(),
        signal.into(),
        run.pc().get().to_string(),
        run.executed().to_string(),
        budget.remaining().to_string(),
        status(&run)?.into(),
        input0,
        input_taint0,
        input1,
        input_taint1,
        output0,
        output_taint0,
        output2,
        output_taint2,
        events,
        ticket,
    ]
    .join("|"))
}

#[test]
fn suspend_drive_replays_tlc_edges() -> Result<(), String> {
    let rows = include_str!("../../../../tests/fixtures/suspend_drive.txt");
    let expected = [
        "ask_budget_zero",
        "ask_missing",
        "ask_success",
        "ask_timeout_float",
        "ask_timeout_missing",
        "ask_timeout_wrong_type",
        "ask_wrong_type",
        "ask_resume_budget_zero",
        "ask_resume_missing",
        "ask_resume_secret_success",
        "ask_resume_success",
        "do_budget_zero",
        "do_capability_denied",
        "do_contract_success",
        "do_missing_contract",
        "do_missing_input",
        "do_secret_input",
        "do_unknown_contract",
        "error_handler_budget_zero",
        "error_handler_success",
        "retry_check_body",
        "retry_check_body_secret",
        "retry_check_budget_zero",
        "retry_check_default_body",
        "retry_check_exhausted",
        "retry_check_input_overflow",
        "retry_check_negative",
        "retry_check_overflow",
        "retry_check_overflow_budget_zero",
        "retry_check_wrong_type",
        "wait_event_budget_zero",
        "wait_event_missing",
        "wait_event_success",
        "wait_event_timeout_float",
        "wait_event_timeout_missing",
        "wait_event_timeout_wrong_type",
        "wait_event_wrong_type",
        "wait_until_budget_zero",
        "wait_until_float",
        "wait_until_missing",
        "wait_until_success",
        "wait_until_wrong_type",
    ];
    let mut missing = std::collections::BTreeSet::from(expected);
    let mut problems = Vec::new();
    for row in rows.lines() {
        let mut fields = row.split('|');
        let case = fields.nth(1).ok_or("missing case")?;
        if !missing.remove(case) {
            return Err(format!("duplicate or unexpected case {case}"));
        }
        let units = fields
            .next()
            .ok_or("missing budget")?
            .parse::<u64>()
            .map_err(|e| e.to_string())?;
        let inputs = [fields.nth(7), fields.next(), fields.next(), fields.next()];
        let [Some(a), Some(ta), Some(b), Some(tb)] = inputs else {
            return Err(format!("missing pre-state: {row}"));
        };
        match run_case(case, [a, ta, b, tb], units) {
            Ok(actual) if actual == row => {}
            Ok(actual) => problems.push(format!("expected {row}\nactual   {actual}")),
            Err(e) => problems.push(format!("{case}: {e}")),
        }
    }
    if !missing.is_empty() || !problems.is_empty() {
        return Err(format!(
            "missing {missing:?} mismatches: {}",
            problems.join("\n")
        ));
    }
    Ok(())
}
