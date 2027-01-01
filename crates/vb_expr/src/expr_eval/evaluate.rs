#![forbid(unsafe_code)]

use vb_core::numeric::{self, NumericError};
use vb_core::value_store::ValueStore;
use vb_core::{ConstValue, ExprOp, ExprProgram, SlotValue};

use super::helper_store::eval_helper_op_with_store;
use super::ops::{eval_binary_op, eval_unary_op, map_numeric};
use super::vm_stack::{VmStack, pop_pair, pop_value, push_value};
use crate::lexer::{BinaryOp, UnaryOp};
use crate::{ExprError, ExprResult};
use vb_core::limits::{MAX_EXPRESSION_OPS, MAX_EXPRESSION_STACK};

pub fn eval_expr_program(
    program: &ExprProgram,
    slots: &[Option<SlotValue>],
    constants: &[ConstValue],
) -> ExprResult<SlotValue> {
    let mut store = ValueStore::new();
    eval_expr_program_with_store(program, slots, constants, &mut store)
}

pub fn eval_expr_program_with_store(
    program: &ExprProgram,
    slots: &[Option<SlotValue>],
    constants: &[ConstValue],
    store: &mut ValueStore,
) -> ExprResult<SlotValue> {
    if program.ops.len() > MAX_EXPRESSION_OPS {
        return Err(ExprError::BytecodeTooLong {
            len: program.ops.len(),
            max: MAX_EXPRESSION_OPS,
        });
    }
    let mut stack = VmStack::new();
    let mut index = 0usize;
    while index < program.ops.len() {
        let op = *program
            .ops
            .as_ref()
            .get(index)
            .ok_or(ExprError::UnexpectedEof)?;
        eval_expr_op_with_store(op, &mut stack, slots, constants, store)?;
        index = next_index(index)?;
    }
    finish_stack(&mut stack)
}

fn next_index(index: usize) -> ExprResult<usize> {
    index.checked_add(1).ok_or(ExprError::UnexpectedEof)
}

fn finish_stack(stack: &mut VmStack) -> ExprResult<SlotValue> {
    if stack.len() == 1 {
        pop_value(stack)
    } else if stack.is_empty() {
        Err(ExprError::StackUnderflow)
    } else {
        Err(ExprError::StackOverflow {
            max: MAX_EXPRESSION_STACK,
        })
    }
}

fn eval_expr_op_with_store(
    op: ExprOp,
    stack: &mut VmStack,
    slots: &[Option<SlotValue>],
    constants: &[ConstValue],
    store: &mut ValueStore,
) -> ExprResult<()> {
    stack.reset_operand_taint();
    let result = eval_expr_op_inner(op, stack, slots, constants, store);
    stack.reset_operand_taint();
    result
}

fn eval_expr_op_inner(
    op: ExprOp,
    stack: &mut VmStack,
    slots: &[Option<SlotValue>],
    constants: &[ConstValue],
    store: &mut ValueStore,
) -> ExprResult<()> {
    match op {
        ExprOp::LoadSlot(idx) => eval_load_slot(stack, slots, idx),
        ExprOp::LoadConst(idx) => eval_load_const(stack, constants, idx),
        ExprOp::Eq => eval_eq(stack, true),
        ExprOp::NotEq => eval_eq(stack, false),
        ExprOp::And => eval_binary_stack(stack, BinaryOp::And),
        ExprOp::Or => eval_binary_stack(stack, BinaryOp::Or),
        ExprOp::Not => eval_unary_stack(stack, UnaryOp::Not),
        ExprOp::Add => eval_binary_stack(stack, BinaryOp::Add),
        ExprOp::Sub => eval_binary_stack(stack, BinaryOp::Sub),
        ExprOp::Mul => eval_binary_stack(stack, BinaryOp::Mul),
        ExprOp::Div => eval_binary_stack(stack, BinaryOp::Div),
        ExprOp::EuclidDiv => eval_numeric_stack(stack, numeric::div_euclid),
        ExprOp::EuclidRem => eval_numeric_stack(stack, numeric::rem_euclid),
        ExprOp::Gt => eval_binary_stack(stack, BinaryOp::Gt),
        ExprOp::Gte => eval_binary_stack(stack, BinaryOp::Gte),
        ExprOp::Lt => eval_binary_stack(stack, BinaryOp::Lt),
        ExprOp::Lte => eval_binary_stack(stack, BinaryOp::Lte),
        _ => eval_helper_op_with_store(op, stack, store),
    }
}

fn eval_load_slot(
    stack: &mut VmStack,
    slots: &[Option<SlotValue>],
    idx: vb_core::SlotIdx,
) -> ExprResult<()> {
    let value = slots
        .get(idx.as_usize())
        .and_then(|opt| *opt)
        .ok_or(ExprError::StackUnderflow)?;
    push_value(stack, value)
}

fn eval_load_const(
    stack: &mut VmStack,
    constants: &[ConstValue],
    idx: vb_core::ConstIdx,
) -> ExprResult<()> {
    let constant = constants
        .get(idx.as_usize())
        .ok_or(ExprError::UnexpectedEof)?;
    let value = constant
        .to_slot_value()
        .map_err(|_| ExprError::UnexpectedEof)?;
    push_value(stack, value)
}

fn eval_eq(stack: &mut VmStack, positive: bool) -> ExprResult<()> {
    let (left, right) = pop_pair(stack)?;
    push_value(stack, SlotValue::Bool((left == right) == positive))
}

fn eval_binary_stack(stack: &mut VmStack, op: BinaryOp) -> ExprResult<()> {
    let (left, right) = pop_pair(stack)?;
    let value = eval_binary_op(op, left, right)?;
    push_value(stack, value)
}

fn eval_numeric_stack(
    stack: &mut VmStack,
    op: fn(SlotValue, SlotValue) -> Result<SlotValue, NumericError>,
) -> ExprResult<()> {
    let (left, right) = pop_pair(stack)?;
    push_value(stack, op(left, right).map_err(map_numeric)?)
}

fn eval_unary_stack(stack: &mut VmStack, op: UnaryOp) -> ExprResult<()> {
    let value = pop_value(stack)?;
    let result = eval_unary_op(op, value)?;
    push_value(stack, result)
}

#[cfg(test)]
#[path = "taint_error_tests.rs"]
mod taint_error_tests;
