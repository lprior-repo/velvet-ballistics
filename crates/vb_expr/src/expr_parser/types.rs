#![forbid(unsafe_code)]

use vb_core::FiniteF64;

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ExprAst {
    Literal(ExprLiteral),
    Reference(Box<str>),
    Unary {
        op: crate::lexer::UnaryOp,
        expr: Box<ExprAst>,
    },
    Binary {
        op: crate::lexer::BinaryOp,
        left: Box<ExprAst>,
        right: Box<ExprAst>,
    },
    Helper {
        name: ExprHelper,
        args: Box<[ExprAst]>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ExprLiteral {
    Null,
    Bool(bool),
    I64(i64),
    F64(FiniteF64),
    Text(Box<str>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ExprHelper {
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
}
