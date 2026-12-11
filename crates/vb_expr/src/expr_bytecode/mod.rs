#![forbid(unsafe_code)]
//! Cold-path expression AST to bytecode compiler with constant folding.

use crate::parser::ExprAst;
use crate::{ExprError, ExprResult};
use vb_core::{ConstIdx, ConstValue, CoreError, ExprOp, ExprProgram, SlotIdx};

pub mod fold;
mod lower;
use lower::{lower_expr, validate_op_count};
#[cfg(test)]
pub mod tests;

#[cfg(test)]
mod bytecode_ast_equiv_tests;

/// Maximum bytecode operations per expression.
const MAX_OPS: usize = 256;
/// Maximum constant pool entries.
const MAX_CONSTANTS: usize = 65_535;
/// Maximum AST recursion depth permitted during bytecode lowering.
const MAX_LOWER_DEPTH: usize = 256;
/// Maximum AST recursion depth permitted during constant folding.
const MAX_FOLD_DEPTH: usize = 256;

/// Compiles an expression AST into bounded bytecode and its ordered constants.
pub fn compile_expr_to_bytecode(ast: &ExprAst) -> ExprResult<(ExprProgram, Vec<ConstValue>)> {
    let mut constants = Vec::new();
    let program = compile_expr_with_pool(ast, &mut constants)?;
    Ok((program, constants))
}

/// Compiles an expression AST into bytecode using an external constant pool.
pub fn compile_expr_with_pool(
    ast: &ExprAst,
    constants: &mut Vec<ConstValue>,
) -> ExprResult<ExprProgram> {
    let mut ops = Vec::new();
    let resolver = RejectingResolver;
    lower_expr(ast, constants, &mut ops, &resolver, 0)?;
    validate_op_count(&ops)?;
    ExprProgram::try_from_ops(ops.into_boxed_slice()).map_err(core_to_expr)
}

/// Resolves a source reference into a numeric runtime slot.
pub trait ReferenceResolver {
    /// Returns the slot for `reference`, or `None` when the reference is unknown.
    fn resolve_reference(&self, reference: &str) -> Option<SlotIdx>;
}

impl<F> ReferenceResolver for F
where
    F: Fn(&str) -> Option<SlotIdx>,
{
    fn resolve_reference(&self, reference: &str) -> Option<SlotIdx> {
        self(reference)
    }
}

struct RejectingResolver;

impl ReferenceResolver for RejectingResolver {
    fn resolve_reference(&self, _reference: &str) -> Option<SlotIdx> {
        None
    }
}

/// Lexes, parses, and compiles source using resolver-driven reference lowering.
pub fn compile_expr<R>(source: &str, resolver: &R) -> ExprResult<(ExprProgram, Vec<ConstValue>)>
where
    R: ReferenceResolver,
{
    let tokens = crate::lexer::lex_expr(source)?;
    let ast = crate::parser::parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = compile_expr_with_resolver(&ast, &mut constants, resolver)?;
    Ok((program, constants))
}

/// Compiles an AST into bytecode using an external constant pool and resolver.
pub fn compile_expr_with_resolver<R>(
    ast: &ExprAst,
    constants: &mut Vec<ConstValue>,
    resolver: &R,
) -> ExprResult<ExprProgram>
where
    R: ReferenceResolver,
{
    let mut ops = Vec::new();
    lower_expr(ast, constants, &mut ops, resolver, 0)?;
    validate_op_count(&ops)?;
    ExprProgram::try_from_ops(ops.into_boxed_slice()).map_err(core_to_expr)
}

/// Attempts constant folding on an expression AST.
pub fn const_fold_expr(ast: &ExprAst) -> Option<ConstValue> {
    const_fold_expr_depth(ast, 0)
}

fn const_fold_expr_depth(ast: &ExprAst, depth: usize) -> Option<ConstValue> {
    if depth > MAX_FOLD_DEPTH {
        return None;
    }
    match ast {
        ExprAst::Literal(lit) => fold::fold_literal(lit),
        ExprAst::Unary { op, expr } => fold::fold_unary_depth(*op, expr, depth),
        ExprAst::Binary { op, left, right } => fold::fold_binary_depth(*op, left, right, depth),
        ExprAst::Reference(_) | ExprAst::Helper { .. } => None,
    }
}

/// Pushes a constant value into a pool and returns its index.
pub fn push_constant(value: ConstValue, constants: &mut Vec<ConstValue>) -> ExprResult<ConstIdx> {
    let index = u16::try_from(constants.len()).map_err(|_| ExprError::ConstantPoolOverflow)?;
    if constants.len() >= MAX_CONSTANTS {
        return Err(ExprError::ConstantPoolOverflow);
    }
    constants.push(value);
    Ok(ConstIdx::new(index))
}

fn push_op(ops: &mut Vec<ExprOp>, op: ExprOp) -> ExprResult<()> {
    if ops.len() >= MAX_OPS {
        return Err(ExprError::BytecodeTooLong {
            len: ops.len().saturating_add(1),
            max: MAX_OPS,
        });
    }
    ops.push(op);
    Ok(())
}

/// Validates bytecode stack usage against the expression stack limit.
pub fn check_expr_stack_bound(ops: &[ExprOp]) -> ExprResult<u8> {
    vb_core::check_expr_stack_bound(ops, vb_core::limits::MAX_EXPRESSION_STACK)
        .map_err(core_to_expr)
}

fn core_to_expr(error: CoreError) -> ExprError {
    match error {
        CoreError::ExpressionStackUnderflow => ExprError::StackUnderflow,
        CoreError::ExpressionStackOverflow { max } => ExprError::StackOverflow { max },
        CoreError::ResourceLimitExceeded { resource: _ } => ExprError::BytecodeTooLong {
            len: MAX_OPS.saturating_add(1),
            max: MAX_OPS,
        },
        _ => ExprError::UnexpectedEof,
    }
}
