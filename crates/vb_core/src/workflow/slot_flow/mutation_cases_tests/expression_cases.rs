use super::{TestResult, accepts, expression_parts, rejects, slot, step};
use crate::workflow::{
    CompiledNodeKind as K, ExprOp as Op, InputSlotKind as In, SlotFlowFailure as Fail,
    WorkflowParts,
};

type Built = Result<WorkflowParts, Box<dyn std::error::Error>>;

fn load(raw: u16) -> Op {
    Op::LoadSlot(slot(raw))
}

fn chain(ops: Vec<Op>, inputs: &[In]) -> Built {
    expression_parts(ops, inputs, K::Nop)
}

fn unary(op: Op, kind: In) -> Built {
    chain(vec![load(0), op], &[kind])
}

fn binary(op: Op, left: In, right: In) -> Built {
    chain(vec![load(0), load(1), op], &[left, right])
}

fn retry(ops: Vec<Op>, inputs: &[In]) -> Built {
    expression_parts(
        ops,
        inputs,
        K::RetryCheck {
            policy_slot: slot(2),
            body: step(2),
            exhausted: step(2),
        },
    )
}

#[test]
fn length_and_empty_accept_null_symbol_list_and_object() -> TestResult {
    for kind in [In::Null, In::Symbol, In::List, In::Object] {
        accepts(&unary(Op::Length, kind)?)?;
        accepts(&unary(Op::Empty, kind)?)?;
    }
    Ok(())
}

#[test]
fn length_and_empty_reject_bool_number_and_blob_operands() -> TestResult {
    for kind in [In::Bool, In::I64, In::F64, In::Blob] {
        rejects(&unary(Op::Length, kind)?, Fail::IncompatibleType)?;
        rejects(&unary(Op::Empty, kind)?, Fail::IncompatibleType)?;
    }
    Ok(())
}

#[test]
fn not_accepts_empty_result_and_rejects_length_result() -> TestResult {
    accepts(&chain(vec![load(0), Op::Empty, Op::Not], &[In::List])?)?;
    rejects(
        &chain(vec![load(0), Op::Length, Op::Not], &[In::List])?,
        Fail::IncompatibleType,
    )
}

#[test]
fn count_accepts_null_and_list_operands_only() -> TestResult {
    accepts(&unary(Op::Count, In::Null)?)?;
    accepts(&unary(Op::Count, In::List)?)?;
    rejects(&unary(Op::Count, In::Symbol)?, Fail::IncompatibleType)?;
    rejects(&unary(Op::Count, In::Object)?, Fail::IncompatibleType)
}

#[test]
fn sum_and_unique_accept_lists_and_reject_scalars() -> TestResult {
    accepts(&unary(Op::Sum, In::List)?)?;
    accepts(&unary(Op::Unique, In::List)?)?;
    rejects(&unary(Op::Sum, In::I64)?, Fail::IncompatibleType)?;
    rejects(&unary(Op::Unique, In::I64)?, Fail::IncompatibleType)
}

#[test]
fn count_of_unique_list_is_accepted_and_count_of_sum_is_rejected() -> TestResult {
    accepts(&chain(vec![load(0), Op::Unique, Op::Count], &[In::List])?)?;
    rejects(
        &chain(vec![load(0), Op::Sum, Op::Count], &[In::List])?,
        Fail::IncompatibleType,
    )
}

#[test]
fn integer_addition_is_accepted_as_retry_policy() -> TestResult {
    accepts(&retry(
        vec![load(0), load(1), Op::Add],
        &[In::I64, In::I64],
    )?)
}

#[test]
fn float_addition_is_rejected_as_retry_policy() -> TestResult {
    rejects(
        &retry(vec![load(0), load(1), Op::Add], &[In::F64, In::F64])?,
        Fail::IncompatibleType,
    )?;
    rejects(
        &retry(vec![load(0), load(1), Op::Add], &[In::I64, In::F64])?,
        Fail::IncompatibleType,
    )
}

#[test]
fn addition_result_cannot_be_negated_or_counted() -> TestResult {
    rejects(
        &chain(
            vec![load(0), load(1), Op::Add, Op::Not],
            &[In::I64, In::I64],
        )?,
        Fail::IncompatibleType,
    )?;
    rejects(
        &chain(
            vec![load(0), load(1), Op::Add, Op::Count],
            &[In::I64, In::I64],
        )?,
        Fail::IncompatibleType,
    )?;
    rejects(
        &chain(
            vec![load(0), load(1), Op::Add, Op::Count],
            &[In::F64, In::F64],
        )?,
        Fail::IncompatibleType,
    )
}

#[test]
fn arithmetic_rejects_non_numeric_left_operand() -> TestResult {
    rejects(
        &binary(Op::Add, In::Symbol, In::I64)?,
        Fail::IncompatibleType,
    )
}

#[test]
fn contains_accepts_symbol_needle_in_symbol_and_any_element_of_list() -> TestResult {
    accepts(&binary(Op::Contains, In::Symbol, In::Symbol)?)?;
    accepts(&binary(Op::Contains, In::List, In::Symbol)?)?;
    accepts(&binary(Op::Contains, In::List, In::I64)?)
}

#[test]
fn contains_rejects_non_symbol_or_list_haystack_and_non_symbol_needle() -> TestResult {
    rejects(
        &binary(Op::Contains, In::Symbol, In::I64)?,
        Fail::IncompatibleType,
    )?;
    rejects(
        &binary(Op::Contains, In::I64, In::Symbol)?,
        Fail::IncompatibleType,
    )?;
    rejects(
        &binary(Op::Contains, In::Object, In::Symbol)?,
        Fail::IncompatibleType,
    )
}

#[test]
fn starts_with_and_ends_with_require_symbol_operands() -> TestResult {
    for op in [Op::StartsWith, Op::EndsWith] {
        accepts(&binary(op, In::Symbol, In::Symbol)?)?;
        rejects(&binary(op, In::Symbol, In::I64)?, Fail::IncompatibleType)?;
        rejects(&binary(op, In::I64, In::Symbol)?, Fail::IncompatibleType)?;
        rejects(&binary(op, In::List, In::Symbol)?, Fail::IncompatibleType)?;
    }
    Ok(())
}

#[test]
fn has_requires_object_and_symbol_operands() -> TestResult {
    accepts(&binary(Op::Has, In::Object, In::Symbol)?)?;
    rejects(
        &binary(Op::Has, In::Object, In::I64)?,
        Fail::IncompatibleType,
    )?;
    rejects(
        &binary(Op::Has, In::Symbol, In::Symbol)?,
        Fail::IncompatibleType,
    )
}

#[test]
fn merge_requires_object_operands() -> TestResult {
    accepts(&binary(Op::Merge, In::Object, In::Object)?)?;
    rejects(
        &binary(Op::Merge, In::Object, In::I64)?,
        Fail::IncompatibleType,
    )?;
    rejects(
        &binary(Op::Merge, In::I64, In::Object)?,
        Fail::IncompatibleType,
    )
}
