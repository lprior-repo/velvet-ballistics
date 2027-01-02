//! Semantic types. A `Ty` is a union of join-free alternatives (spec: "Types").
//! The `types` lane owns meet, join, inclusion, kind forms, defaults and resolution from `ast::Type`.
use std::collections::BTreeMap;

/// A type and its default part. An empty `alts` is bottom.
#[derive(Clone, Debug, PartialEq)]
pub struct Ty {
    pub alts: Vec<Alt>,
    /// `None` is "no default part", which differs from `Some(vec![])`, the empty one.
    pub default: Option<Vec<Alt>>,
}

/// Inclusive integer range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Range {
    pub lo: i64,
    pub hi: i64,
}

/// Inclusive float range with open ends where a strict bound was written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloatRange {
    pub lo: f64,
    pub hi: f64,
    pub lo_open: bool,
    pub hi_open: bool,
}

/// Inclusive length range. `hi == None` means no written limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Len {
    pub lo: u64,
    pub hi: Option<u64>,
}

/// One join-free alternative.
#[derive(Clone, Debug, PartialEq)]
pub enum Alt {
    /// `_`
    Top,
    Null,
    Unit,
    Bool(Option<bool>),
    /// Sorted disjoint ranges. `explicit` records whether both ends were written.
    Int {
        ranges: Vec<Range>,
        siblings: Vec<Sibling>,
        lo_written: bool,
        hi_written: bool,
    },
    Instant {
        ranges: Vec<Range>,
        siblings: Vec<Sibling>,
    },
    Float {
        ranges: Vec<FloatRange>,
        lo_written: bool,
        hi_written: bool,
    },
    Str {
        text: Text,
        len: Len,
    },
    Bytes {
        len: Len,
    },
    List {
        item: Box<Ty>,
        len: Len,
    },
    Dict {
        key: Box<Ty>,
        value: Box<Ty>,
        len: Len,
    },
    Tuple(Vec<Ty>),
    Record(Record),
    Option(Box<Ty>),
    Result(Box<Ty>, Box<Ty>),
    Variant(Vec<(String, Ty)>),
}

/// A bound that names a sibling field of the innermost enclosing record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sibling {
    pub op: crate::ast::RelOp,
    pub field: String,
}

/// Constraint on the content of a text: every positive pattern and no negative one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Text {
    Any,
    Literal(String),
    Constrained {
        matches: Vec<String>,
        excludes: Vec<String>,
        order: Vec<(crate::ast::RelOp, String)>,
    },
}

/// Record alternative.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub fields: BTreeMap<String, Field>,
    pub open: bool,
}

/// Record field.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub presence: crate::ast::Presence,
    /// Wire name, equal to the field name when none was written.
    pub wire: String,
    pub ty: Ty,
}

/// Resolved declarations. The `types` lane owns its content.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Types {
    pub effective: BTreeMap<String, Ty>,
}
