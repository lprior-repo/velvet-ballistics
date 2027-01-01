#![forbid(unsafe_code)]

use crate::errors::{CoreError, CoreResult};
use crate::ids::{AccessorIdx, ConstIdx, SlotIdx};
use crate::limits::{MAX_EXPRESSION_OPS, MAX_EXPRESSION_STACK};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExprProgram {
    pub ops: Box<[ExprOp]>,
    pub max_stack: u8,
}

impl ExprProgram {
    pub fn try_from_ops(ops: Box<[ExprOp]>) -> CoreResult<Self> {
        let max_stack = check_expr_stack_bound(&ops, MAX_EXPRESSION_STACK)?;
        Ok(Self { ops, max_stack })
    }

    pub fn try_from_parts(ops: Box<[ExprOp]>, max_stack: u8) -> CoreResult<Self> {
        let computed = check_expr_stack_bound(&ops, max_stack)?;
        if super::stack_policy::exact(computed, max_stack) {
            Ok(Self { ops, max_stack })
        } else {
            Err(CoreError::InvalidCompiledWorkflow {
                reason: "expression max_stack mismatch",
            })
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum ExprOp {
    LoadSlot(SlotIdx),
    LoadConst(ConstIdx),
    LoadAccessor(AccessorIdx),
    Eq,
    NotEq,
    Gt,
    Gte,
    Lt,
    Lte,
    And,
    Or,
    Not,
    Add,
    Sub,
    Mul,
    Div,
    Contains,
    StartsWith,
    EndsWith,
    Has,
    Exists,
    Length,
    Empty,
    Append,
    AppendIf,
    Merge,
    Sum,
    Count,
    Unique,
    /// Integer quotient whose remainder is never negative.
    EuclidDiv,
    /// Integer remainder in `0..abs(divisor)`.
    EuclidRem,
}

pub fn check_expr_stack_bound(ops: &[ExprOp], capacity: u8) -> CoreResult<u8> {
    validate_expr_op_count(ops)?;
    let mut depth = 0u8;
    let mut required = 0u8;
    for op in ops {
        depth = apply_expr_stack_effect(depth, *op)?;
        required = super::stack_policy::observe(required, depth);
        validate_expr_stack_capacity(required, capacity)?;
    }
    validate_expr_final_depth(depth)?;
    Ok(required)
}

fn validate_expr_op_count(ops: &[ExprOp]) -> CoreResult<()> {
    if !super::compile_limits::fits_count(ops.len(), MAX_EXPRESSION_OPS) {
        Err(CoreError::ResourceLimitExceeded {
            resource: "expression ops",
        })
    } else {
        Ok(())
    }
}

// Only two errors can occur while walking the bytecode. Carry the small
// discriminator and limit through each step and convert on the error path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StackFailure {
    Underflow,
    Overflow(u8),
}

impl From<StackFailure> for CoreError {
    fn from(error: StackFailure) -> Self {
        match error {
            StackFailure::Underflow => Self::ExpressionStackUnderflow,
            StackFailure::Overflow(max) => Self::ExpressionStackOverflow { max },
        }
    }
}

fn apply_expr_stack_effect(depth: u8, op: ExprOp) -> Result<u8, StackFailure> {
    let effect = expr_stack_effect(op);
    let consumed = depth
        .checked_sub(effect.pop)
        .ok_or(StackFailure::Underflow)?;
    consumed
        .checked_add(effect.push)
        .ok_or(StackFailure::Overflow(MAX_EXPRESSION_STACK))
}

fn validate_expr_stack_capacity(required: u8, capacity: u8) -> Result<(), StackFailure> {
    if super::compile_limits::fits_amount(u64::from(required), u64::from(capacity))
        && super::compile_limits::fits_amount(u64::from(required), u64::from(MAX_EXPRESSION_STACK))
    {
        Ok(())
    } else {
        Err(StackFailure::Overflow(capacity))
    }
}

fn validate_expr_final_depth(depth: u8) -> CoreResult<()> {
    match depth {
        0 => Err(CoreError::ExpressionStackUnderflow),
        1 => Ok(()),
        _ => Err(CoreError::InvalidCompiledWorkflow {
            reason: "expression leaves non-single result",
        }),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StackEffect {
    pop: u8,
    push: u8,
}

const fn expr_stack_effect(op: ExprOp) -> StackEffect {
    match op {
        ExprOp::LoadSlot(_) | ExprOp::LoadConst(_) | ExprOp::LoadAccessor(_) => effect(0, 1),
        ExprOp::Not
        | ExprOp::Exists
        | ExprOp::Length
        | ExprOp::Empty
        | ExprOp::Sum
        | ExprOp::Count
        | ExprOp::Unique => effect(1, 1),
        ExprOp::AppendIf => effect(3, 1),
        _ => effect(2, 1),
    }
}

const fn effect(pop: u8, push: u8) -> StackEffect {
    StackEffect { pop, push }
}

#[test]
fn operator_arity_matches_minimal_programs() -> Result<(), Box<dyn std::error::Error>> {
    use ExprOp::{
        Add, And, Append, AppendIf, Contains, Count, Div, Empty, EndsWith, Eq, EuclidDiv,
        EuclidRem, Exists, Gt, Gte, Has, Length, LoadAccessor, LoadConst, LoadSlot, Lt, Lte, Merge,
        Mul, Not, NotEq, Or, StartsWith, Sub, Sum, Unique,
    };
    let load = LoadSlot(SlotIdx::new(0));
    let arities: [&[ExprOp]; 4] = [
        &[
            load,
            LoadConst(ConstIdx::new(0)),
            LoadAccessor(AccessorIdx::new(0)),
        ],
        &[Not, Exists, Length, Empty, Sum, Count, Unique],
        &[
            Eq, NotEq, Gt, Gte, Lt, Lte, And, Or, Add, Sub, Mul, Div, Contains, StartsWith,
            EndsWith, Has, Append, Merge, EuclidDiv, EuclidRem,
        ],
        &[AppendIf],
    ];
    for (arity, operators) in arities.into_iter().enumerate() {
        for &op in operators {
            let effect = expr_stack_effect(op);
            check_assert_eq!((usize::from(effect.pop), effect.push), (arity, 1));
            for operands in 0..=4 {
                let mut program = vec![load; operands];
                program.push(op);
                check_assert_eq!(
                    check_expr_stack_bound(&program, 4).is_ok(),
                    operands == arity
                );
            }
        }
    }
    Ok(())
}

#[test]
fn stack_bound_reports_first_error_for_every_load_prefix() -> Result<(), Box<dyn std::error::Error>>
{
    let ops = [ExprOp::LoadConst(ConstIdx::new(0)); MAX_EXPRESSION_OPS + 1];
    for capacity in 0..=u8::MAX {
        let limit = usize::from(capacity.min(MAX_EXPRESSION_STACK));
        for len in 0..=ops.len() {
            let expected = match len {
                n if n > MAX_EXPRESSION_OPS => Err(CoreError::ResourceLimitExceeded {
                    resource: "expression ops",
                }),
                0 => Err(CoreError::ExpressionStackUnderflow),
                n if n > limit => Err(CoreError::ExpressionStackOverflow { max: capacity }),
                1 => Ok(1),
                _ => Err(CoreError::InvalidCompiledWorkflow {
                    reason: "expression leaves non-single result",
                }),
            };
            check_assert_eq!(check_expr_stack_bound(&ops[..len], capacity), expected);
        }
    }
    check_assert_eq!(
        check_expr_stack_bound(&[ExprOp::Add, ops[0]], 0),
        Err(CoreError::ExpressionStackUnderflow)
    );
    Ok(())
}
