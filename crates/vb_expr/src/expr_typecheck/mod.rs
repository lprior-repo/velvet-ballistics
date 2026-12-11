#![forbid(unsafe_code)]
//! Compile-time type inference for expression ASTs.

use crate::parser::{ExprAst, ExprHelper, ExprLiteral, helper_arity, helper_name};
use crate::{ExprError, ExprResult};

mod helper_typecheck;
#[cfg(test)]
pub mod tests;

/// Maximum AST recursion depth permitted during type checking.
const MAX_TYPECHECK_DEPTH: usize = 256;

/// Inferred expression type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ExprType {
    /// Null type.
    Null,
    /// Boolean type.
    Bool,
    /// Signed integer type.
    I64,
    /// Finite floating-point type.
    F64,
    /// String / symbol type.
    Text,
    /// List type.
    List,
    /// Object type.
    Object,
    /// Type could not be determined statically.
    Unknown,
}

/// Type context providing known variable types for type inference.
#[derive(Debug, Clone)]
pub struct TypeContext {
    /// Known variable types keyed by reference name.
    variables: Vec<(Box<str>, ExprType)>,
}

impl TypeContext {
    /// Creates an empty type context.
    #[must_use]
    pub fn new() -> Self {
        Self {
            variables: Vec::new(),
        }
    }

    /// Adds a variable type to the context.
    pub fn add_variable(&mut self, name: Box<str>, ty: ExprType) {
        self.variables.push((name, ty));
    }

    /// Looks up the type of a variable by name.
    pub fn lookup(&self, name: &str) -> ExprType {
        self.variables
            .iter()
            .rev()
            .find(|(n, _)| n.as_ref() == name)
            .map_or(ExprType::Unknown, |(_, ty)| *ty)
    }
}

impl Default for TypeContext {
    fn default() -> Self {
        Self::new()
    }
}

/// Infers the result type of an expression AST.
pub fn typecheck_expr(expr: &ExprAst, context: &TypeContext) -> ExprResult<ExprType> {
    typecheck_expr_depth(expr, context, 0)
}

fn typecheck_expr_depth(
    expr: &ExprAst,
    context: &TypeContext,
    depth: usize,
) -> ExprResult<ExprType> {
    if depth > MAX_TYPECHECK_DEPTH {
        return Err(ExprError::ParseDepthExceeded {
            max: MAX_TYPECHECK_DEPTH,
        });
    }
    match expr {
        ExprAst::Literal(lit) => Ok(infer_literal(lit)),
        ExprAst::Reference(name) => Ok(context.lookup(name)),
        ExprAst::Unary { op, expr: inner } => typecheck_unary(*op, inner, context, depth),
        ExprAst::Binary { op, left, right } => typecheck_binary(*op, left, right, context, depth),
        ExprAst::Helper { name, args } => typecheck_helper(*name, args, context, depth),
    }
}

fn infer_literal(lit: &ExprLiteral) -> ExprType {
    match lit {
        ExprLiteral::Null => ExprType::Null,
        ExprLiteral::Bool(_) => ExprType::Bool,
        ExprLiteral::I64(_) => ExprType::I64,
        ExprLiteral::Text(_) => ExprType::Text,
        ExprLiteral::F64(_) => ExprType::F64,
    }
}

fn typecheck_unary(
    op: crate::lexer::UnaryOp,
    inner: &ExprAst,
    ctx: &TypeContext,
    depth: usize,
) -> ExprResult<ExprType> {
    let inner_ty = typecheck_expr_depth(inner, ctx, depth.saturating_add(1))?;
    match op {
        crate::lexer::UnaryOp::Not => {
            if inner_ty == ExprType::Bool || inner_ty == ExprType::Unknown {
                Ok(ExprType::Bool)
            } else {
                Err(ExprError::TypeMismatch {
                    expected: "boolean".into(),
                    found: type_name(inner_ty),
                })
            }
        }
        crate::lexer::UnaryOp::Neg => {
            if is_numeric(inner_ty) || inner_ty == ExprType::Unknown {
                Ok(inner_ty)
            } else {
                Err(ExprError::TypeMismatch {
                    expected: "number".into(),
                    found: type_name(inner_ty),
                })
            }
        }
    }
}

fn typecheck_binary(
    op: crate::lexer::BinaryOp,
    left: &ExprAst,
    right: &ExprAst,
    ctx: &TypeContext,
    depth: usize,
) -> ExprResult<ExprType> {
    let next_depth = depth.saturating_add(1);
    let left_ty = typecheck_expr_depth(left, ctx, next_depth)?;
    let right_ty = typecheck_expr_depth(right, ctx, next_depth)?;
    match op {
        crate::lexer::BinaryOp::And | crate::lexer::BinaryOp::Or => {
            expect_bool_pair(left_ty, right_ty)?;
            Ok(ExprType::Bool)
        }
        crate::lexer::BinaryOp::Eq | crate::lexer::BinaryOp::NotEq => Ok(ExprType::Bool),
        crate::lexer::BinaryOp::Lt
        | crate::lexer::BinaryOp::Lte
        | crate::lexer::BinaryOp::Gt
        | crate::lexer::BinaryOp::Gte => {
            expect_numeric_pair(left_ty, right_ty)?;
            Ok(ExprType::Bool)
        }
        crate::lexer::BinaryOp::Add
        | crate::lexer::BinaryOp::Sub
        | crate::lexer::BinaryOp::Mul
        | crate::lexer::BinaryOp::Div => {
            expect_numeric_pair(left_ty, right_ty)?;
            Ok(coerce_numeric(left_ty, right_ty))
        }
    }
}

fn typecheck_helper(
    helper: ExprHelper,
    args: &[ExprAst],
    ctx: &TypeContext,
    depth: usize,
) -> ExprResult<ExprType> {
    let expected = helper_arity(helper);
    if args.len() != expected {
        return Err(ExprError::HelperArityMismatch {
            helper: helper_name(helper).into(),
            expected,
            actual: args.len(),
        });
    }

    let next_depth = depth.saturating_add(1);
    let arg_types = args
        .iter()
        .map(|a| typecheck_expr_depth(a, ctx, next_depth))
        .collect::<ExprResult<Vec<_>>>()?;

    helper_typecheck::check_helper_positions(helper, &arg_types)?;

    Ok(helper_typecheck::helper_return_type(helper))
}

fn is_numeric(ty: ExprType) -> bool {
    matches!(ty, ExprType::I64 | ExprType::F64)
}

fn coerce_numeric(left: ExprType, right: ExprType) -> ExprType {
    if left == ExprType::F64 || right == ExprType::F64 {
        ExprType::F64
    } else {
        ExprType::I64
    }
}

fn expect_bool_pair(left: ExprType, right: ExprType) -> ExprResult<()> {
    if (left == ExprType::Bool || left == ExprType::Unknown)
        && (right == ExprType::Bool || right == ExprType::Unknown)
    {
        Ok(())
    } else {
        Err(ExprError::TypeMismatch {
            expected: "boolean".into(),
            found: type_name(if left != ExprType::Bool && left != ExprType::Unknown {
                left
            } else {
                right
            }),
        })
    }
}

fn expect_numeric_pair(left: ExprType, right: ExprType) -> ExprResult<()> {
    if (is_numeric(left) || left == ExprType::Unknown)
        && (is_numeric(right) || right == ExprType::Unknown)
    {
        Ok(())
    } else {
        Err(ExprError::TypeMismatch {
            expected: "number".into(),
            found: type_name(if !is_numeric(left) && left != ExprType::Unknown {
                left
            } else {
                right
            }),
        })
    }
}

pub(super) fn type_name(ty: ExprType) -> String {
    match ty {
        ExprType::Null => "null".into(),
        ExprType::Bool => "boolean".into(),
        ExprType::I64 => "i64".into(),
        ExprType::F64 => "f64".into(),
        ExprType::Text => "text".into(),
        ExprType::List => "list".into(),
        ExprType::Object => "object".into(),
        ExprType::Unknown => "unknown".into(),
    }
}
