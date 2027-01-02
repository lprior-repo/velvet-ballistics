//! Output of phase 3 and input of phases 4 to 6: every expression with its static type and
//! every name resolved. Later phases walk `ast::Program` for control flow and look expressions up
//! here by `Place`, so no phase infers a type twice.
use std::collections::BTreeMap;

use crate::{
    ast::{BinOp, MacroOp, Span},
    ty::{Ty, Types},
    value::Value,
};

/// A program whose data is checked.
#[derive(Clone, Debug)]
pub struct TypedProgram {
    /// Effective types, host met with source.
    pub types: Types,
    pub consts: BTreeMap<String, (Value, Ty)>,
    /// By graph name.
    pub graphs: BTreeMap<String, TypedGraph>,
}

#[derive(Clone, Debug)]
pub struct TypedGraph {
    pub input: Ty,
    pub result: Ty,
    pub requires: Vec<Typed>,
    pub ensures: Vec<Typed>,
    /// By state name.
    pub states: BTreeMap<String, TypedState>,
}

#[derive(Clone, Debug)]
pub struct TypedState {
    /// Slots on entry with their joined types.
    pub slots: BTreeMap<String, Ty>,
    /// Whether only handler edges lead here, so `err` is readable.
    pub handles: bool,
    /// Type of `res` on the `ok` line, `item` and `carry`, where the kind has them.
    pub res: Option<Ty>,
    pub item: Option<Ty>,
    pub carry: Option<Ty>,
    /// Annotations of `uses` and `sets`, by dotted path or slot name.
    pub uses: BTreeMap<String, Ty>,
    pub sets: BTreeMap<String, Ty>,
    pub exprs: BTreeMap<Place, Typed>,
}

/// Where an expression stands in a state.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// The Nth `assert` or `never` line.
    Assert(usize),
    Expect(usize),
    /// The condition of the Nth `when`.
    When(usize),
    /// Route N: the arms in order, then `else`. Zero is the only route of other kinds.
    Set(usize, String),
    Succeed(usize),
    FailErr(usize),
    FailCause(usize),
    /// `dur` or `until` of a wait, `until` of a loop.
    Until,
    /// `args`, `value`, `init`, `items value`, `key`, `out`, by the name of the field.
    Field(&'static str),
    /// Argument of the Nth branch.
    Branch(usize),
    /// Arguments of a reader and a writer.
    SourceArgs,
    SinkArgs,
}

/// An expression with its static type.
#[derive(Clone, Debug)]
pub struct Typed {
    pub node: TypedNode,
    pub ty: Ty,
    /// Set where the place wants a type, so the value must be proved to be in it.
    pub expected: Option<Ty>,
    /// The unit word, if the expression has one.
    pub unit: Option<String>,
    pub span: Span,
}

/// What a name at the root of a path means.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Root {
    In,
    Out,
    Slot(String),
    Const(String),
    Res,
    Err,
    /// Dotted path after `ctx`, such as `run.id`.
    Ctx(String),
    Item,
    Index,
    Carry,
    /// A bound name. The number is unique in the whole expression.
    Bound(u32, String),
}

#[derive(Clone, Debug)]
pub enum TypedNode {
    Value(Value),
    Read(Root),
    /// The type argument of a built-in.
    TypeArg(Ty),
    Not(Box<Typed>),
    Neg(Box<Typed>),
    Binary(BinOp, Box<Typed>, Box<Typed>),
    If(Box<Typed>, Box<Typed>, Box<Typed>),
    Select(Box<Typed>, String),
    Index(Box<Typed>, Box<Typed>),
    Macro {
        on: Box<Typed>,
        op: MacroOp,
        bind: u32,
        body: Box<Typed>,
    },
    Let {
        bind: u32,
        value: Box<Typed>,
        body: Box<Typed>,
    },
    Fold {
        left: bool,
        list: Box<Typed>,
        seed: Box<Typed>,
        acc: u32,
        item: u32,
        body: Box<Typed>,
    },
    Case {
        subject: Box<Typed>,
        arms: Vec<TypedArm>,
    },
    Call {
        name: &'static str,
        args: Vec<Typed>,
    },
    Record(Vec<(String, Typed)>),
    List(Vec<Typed>),
}

#[derive(Clone, Debug)]
pub struct TypedArm {
    /// The literal text or the alternative's name.
    pub label: String,
    pub literal: bool,
    pub bind: Option<u32>,
    pub value: Typed,
}
