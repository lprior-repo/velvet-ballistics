#![forbid(unsafe_code)]

use crate::CompileError;
use vb_core::FiniteF64;

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ParsedExpression {
    Literal(ExpressionLiteral),
    Reference(Box<str>),
    Unary {
        op: UnaryOp,
        expr: Box<ParsedExpression>,
    },
    Binary {
        op: BinaryOp,
        left: Box<ParsedExpression>,
        right: Box<ParsedExpression>,
    },
    HelperCall {
        name: ExpressionHelper,
        args: Box<[ParsedExpression]>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ExpressionHelper {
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

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ExpressionLiteral {
    Null,
    Bool(bool),
    I64(i64),
    F64(FiniteF64),
    Text(Box<str>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum UnaryOp {
    Not,
    Neg,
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

const MAX_EXPRESSION_SOURCE_BYTES: usize = 4096;
const MAX_EXPRESSION_TOKENS: usize = 256;
const MAX_EXPRESSION_DEPTH: u8 = 64;
const MAX_EXPRESSION_DEPTH_USIZE: usize = 64;
const MAX_HELPER_ARGS: usize = 8;

#[derive(Debug, Clone, PartialEq)]
enum TokenKind {
    Integer(i64),
    Float(f64),
    String(Box<str>),
    Reference(Box<str>),
    Ident(Box<str>),
    Operator(BinaryOp),
    Unary(UnaryOp),
    LeftParen,
    RightParen,
    Comma,
    End,
}

#[derive(Debug, Clone, PartialEq)]
struct Token {
    kind: TokenKind,
    index: usize,
}

pub fn parse_expression(source: &str) -> Result<ParsedExpression, CompileError> {
    let tokens = lex(source)?;
    let mut parser = Parser::new(source, tokens);
    parser.parse_complete()
}

#[path = "expression_lexer.rs"]
mod lexer;

#[path = "expression_parser.rs"]
mod parser;

use lexer::lex;
use parser::Parser;
pub(crate) fn parse_helper(name: &str) -> Option<ExpressionHelper> {
    match name {
        "contains" => Some(ExpressionHelper::Contains),
        "starts_with" => Some(ExpressionHelper::StartsWith),
        "ends_with" => Some(ExpressionHelper::EndsWith),
        "has" => Some(ExpressionHelper::Has),
        "exists" => Some(ExpressionHelper::Exists),
        "length" => Some(ExpressionHelper::Length),
        "empty" => Some(ExpressionHelper::Empty),
        "append" => Some(ExpressionHelper::Append),
        "append_if" => Some(ExpressionHelper::AppendIf),
        "merge" => Some(ExpressionHelper::Merge),
        "sum" => Some(ExpressionHelper::Sum),
        "count" => Some(ExpressionHelper::Count),
        "unique" => Some(ExpressionHelper::Unique),
        _ => None,
    }
}

fn limit_error(source: &str, limit: &'static str, max: usize) -> CompileError {
    CompileError::ExpressionLimitExceeded {
        expression: Box::<str>::from(source),
        limit,
        max,
    }
}

fn is_ident_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_'
}

fn is_ident_continue(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn is_reference_continue(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.')
}

#[cfg(test)]
#[path = "expression/tests.rs"]
mod tests;
