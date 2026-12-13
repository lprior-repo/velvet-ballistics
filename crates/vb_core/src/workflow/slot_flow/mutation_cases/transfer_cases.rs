use super::{TestResult, accepts, declare, finish, node, parts, rejects, slot};
use crate::workflow::{
    CompiledNodeKind as K, Deadline, InputSlotKind as In, SlotFlowFailure as Fail, WorkflowParts,
};

type Built = Result<WorkflowParts, Box<dyn std::error::Error>>;

fn wait_until(kind: In) -> Built {
    let mut p = parts(
        vec![
            node(
                0,
                K::WaitUntil {
                    deadline_slot: slot(0),
                },
                None,
                Some(1),
            ),
            finish(1, 0),
        ],
        1,
    );
    declare(&mut p, 0, kind);
    Ok(p)
}

fn wait_event(event: In, timeout: Option<In>) -> Built {
    let mut p = parts(
        vec![
            node(
                0,
                K::WaitEvent {
                    event: slot(0),
                    timeout_slot: match timeout {
                        Some(_) => Deadline::Slot(slot(1)),
                        None => Deadline::Unset,
                    },
                },
                None,
                Some(1),
            ),
            finish(1, 0),
        ],
        2,
    );
    declare(&mut p, 0, event);
    if let Some(kind) = timeout {
        declare(&mut p, 1, kind);
    }
    Ok(p)
}

fn ask(prompt: In, timeout: Option<In>) -> Built {
    let mut p = parts(
        vec![
            node(
                0,
                K::Ask {
                    prompt: slot(0),
                    timeout_slot: match timeout {
                        Some(_) => Deadline::Slot(slot(1)),
                        None => Deadline::Unset,
                    },
                },
                None,
                Some(1),
            ),
            finish(1, 0),
        ],
        2,
    );
    declare(&mut p, 0, prompt);
    if let Some(kind) = timeout {
        declare(&mut p, 1, kind);
    }
    Ok(p)
}

#[test]
fn wait_until_accepts_integer_and_float_deadlines() -> TestResult {
    accepts(&wait_until(In::I64)?)?;
    accepts(&wait_until(In::F64)?)?;
    accepts(&wait_until(In::Any)?)
}

#[test]
fn wait_until_rejects_non_numeric_deadlines() -> TestResult {
    rejects(&wait_until(In::Symbol)?, Fail::IncompatibleType)?;
    rejects(&wait_until(In::Bool)?, Fail::IncompatibleType)?;
    rejects(&wait_until(In::Null)?, Fail::IncompatibleType)
}

#[test]
fn wait_event_accepts_integer_and_float_events() -> TestResult {
    accepts(&wait_event(In::I64, None)?)?;
    accepts(&wait_event(In::F64, None)?)
}

#[test]
fn wait_event_rejects_symbol_and_bool_events() -> TestResult {
    rejects(&wait_event(In::Symbol, None)?, Fail::IncompatibleType)?;
    rejects(&wait_event(In::Bool, None)?, Fail::IncompatibleType)
}

#[test]
fn wait_event_timeout_accepts_integer_and_float_slots() -> TestResult {
    accepts(&wait_event(In::I64, Some(In::I64))?)?;
    accepts(&wait_event(In::I64, Some(In::F64))?)
}

#[test]
fn wait_event_timeout_rejects_symbol_slot() -> TestResult {
    rejects(
        &wait_event(In::I64, Some(In::Symbol))?,
        Fail::IncompatibleType,
    )
}

#[test]
fn ask_prompt_accepts_every_supported_shape() -> TestResult {
    for kind in [
        In::Null,
        In::I64,
        In::F64,
        In::Symbol,
        In::List,
        In::Object,
        In::Blob,
        In::Any,
    ] {
        accepts(&ask(kind, None)?)?;
    }
    Ok(())
}

#[test]
fn ask_prompt_rejects_bool() -> TestResult {
    rejects(&ask(In::Bool, None)?, Fail::IncompatibleType)
}

#[test]
fn ask_timeout_accepts_integer_and_float_slots() -> TestResult {
    accepts(&ask(In::Symbol, Some(In::I64))?)?;
    accepts(&ask(In::Symbol, Some(In::F64))?)
}

#[test]
fn ask_timeout_rejects_symbol_slot() -> TestResult {
    rejects(
        &ask(In::Symbol, Some(In::Symbol))?,
        Fail::IncompatibleType,
    )
}
