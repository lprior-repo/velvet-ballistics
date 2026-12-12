#![forbid(unsafe_code)]

use vb_core::FiniteF64;

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Token {
    Literal(LiteralToken),
    Identifier(Box<str>),
    Operator(BinaryOp),
    Unary(UnaryOp),
    Reference(Box<str>),
    LParen,
    RParen,
    Comma,
    Dollar,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TokenSpan {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpannedToken {
    pub token: Token,
    pub span: TokenSpan,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum LiteralToken {
    Null,
    Bool(bool),
    I64(i64),
    Text(Box<str>),
    F64(FiniteF64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum BinaryOp {
    Or,
    And,
    Eq,
    NotEq,
    Lt,
    Lte,
    Gt,
    Gte,
    Add,
    Sub,
    Mul,
    Div,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum UnaryOp {
    Not,
    Neg,
}
