//! Semantic types. A `Ty` is a union of join-free alternatives (spec: "Types").
//!
//! The representation keeps decoding defaults separate from the values admitted by a type.
//! `Pending` is used only while lowering a meet whose kind has not yet been seen.
mod automaton;
mod encoded;
mod inclusion;
mod lattice;
mod lower;
mod resolve;
mod scalar;
mod siblings;
mod text;
mod values;

use std::collections::BTreeMap;

use crate::ast::{Presence, RelOp};
use crate::diag::{Code, Finding, Phase};
use crate::value::Value;

pub use resolve::Types;

pub(crate) const MAX_ALTERNATIVES: usize = 256;
pub(crate) const MAX_DEPTH: usize = 16;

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

/// Float range with open ends where a strict bound was written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloatRange {
    pub lo: f64,
    pub hi: f64,
    pub lo_open: bool,
    pub hi_open: bool,
}

/// A union of length intervals. `hi == None` is an unbounded upper end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LenRange {
    pub lo: u64,
    pub hi: Option<u64>,
}

/// Length constraints can be a union, as with `len!=n`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Len {
    pub ranges: Vec<LenRange>,
    pub len_written: bool,
}

impl Len {
    pub(crate) fn any() -> Self {
        Self {
            ranges: vec![LenRange { lo: 0, hi: None }],
            len_written: false,
        }
    }

    pub(crate) fn exact(value: u64) -> Self {
        Self {
            ranges: vec![LenRange {
                lo: value,
                hi: Some(value),
            }],
            len_written: true,
        }
    }
    pub(crate) fn contains(&self, value: u64) -> bool {
        self.ranges
            .iter()
            .any(|range| value >= range.lo && range.hi.is_none_or(|hi| value <= hi))
    }
}

/// One join-free alternative.
#[derive(Clone, Debug, PartialEq)]
pub enum Alt {
    /// `_`
    Top,
    Null,
    Unit,
    Bool(Option<bool>),
    /// Sorted disjoint ranges. The flags record written finite endpoints for E_UNBOUNDED.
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
    /// A constraint waiting for the kind in its enclosing meet. Never a completed value type.
    Pending(Vec<Constraint>),
}

/// A bound that names a sibling field of the innermost enclosing record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sibling {
    pub op: RelOp,
    pub field: String,
}

/// A scalar or sibling bound waiting for its kind.
#[derive(Clone, Debug, PartialEq)]
pub enum Bound {
    Int(RelOp, i64),
    Float(RelOp, f64),
    Text(RelOp, String),
    Sibling(RelOp, String),
}

/// A constraint which cannot be applied until the kind in the meet is known.
#[derive(Clone, Debug, PartialEq)]
pub enum Constraint {
    Bound(Bound),
    Len(RelOp, u64),
    Pattern { negated: bool, text: String },
}

/// Constraint on the content of a text: every positive pattern and no negative one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Text {
    Any,
    Literal(String),
    Constrained {
        matches: Vec<String>,
        excludes: Vec<String>,
        order: Vec<(RelOp, String)>,
        /// Literal texts excluded by `!=` bounds.
        not_literals: Vec<String>,
    },
}

/// Record alternative. `rest` is the dictionary constraint applied to otherwise unnamed fields.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub fields: BTreeMap<String, Field>,
    pub open: bool,
    pub len: Len,
    pub len_written: bool,
    pub rest: Option<Box<RecordRest>>,
}

/// The key and value constraints a dictionary contributes to an open record.
#[derive(Clone, Debug, PartialEq)]
pub struct RecordRest {
    pub key: Ty,
    pub value: Ty,
}

/// Record field.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub presence: Presence,
    /// Wire name, equal to the field name when none was written.
    pub wire: String,
    pub ty: Ty,
}

impl Ty {
    #[must_use]
    pub fn bottom() -> Self {
        Self {
            alts: Vec::new(),
            default: None,
        }
    }

    #[must_use]
    pub fn top() -> Self {
        Self {
            alts: vec![Alt::Top],
            default: None,
        }
    }

    #[must_use]
    pub fn one(alt: Alt) -> Self {
        Self {
            alts: vec![alt],
            default: None,
        }
    }

    #[must_use]
    pub fn int(lo: i64, hi: i64) -> Self {
        Self::one(Alt::Int {
            ranges: vec![Range { lo, hi }],
            siblings: Vec::new(),
            lo_written: true,
            hi_written: true,
        })
    }

    #[must_use]
    pub fn string() -> Self {
        Self::one(Alt::Str {
            text: Text::Any,
            len: Len::any(),
        })
    }

    /// Meet two types, including the default-pair rules U0–U2, D0–D2 and M0–M3.
    pub fn meet(&self, other: &Self) -> Phase<Self> {
        lattice::meet(self, other)
    }

    /// Join two types and normalize to at most 256 join-free alternatives.
    pub fn join(&self, other: &Self) -> Phase<Self> {
        lattice::join(self, other)
    }

    /// Decide inclusion exactly, or report E_UNPROVED when a proof limit is reached.
    pub fn is_subset(&self, other: &Self) -> Phase<bool> {
        inclusion::is_subset(self, other)
    }

    pub fn is_bottom(&self) -> Phase<bool> {
        inclusion::is_subset(self, &Self::bottom())
    }

    /// Replace literals and constraints by their kinds and drop defaults and `!`.
    #[must_use]
    pub fn kind_form(&self) -> Self {
        values::kind_form(self)
    }

    pub fn fits(&self, other: &Self) -> Phase<bool> {
        self.kind_form().is_subset(&other.kind_form())
    }

    pub fn compatible(&self, other: &Self) -> Phase<bool> {
        Ok(self.fits(other)? || other.fits(self)?)
    }

    /// Whether this is a closed value type rather than a constraint on unknown fields.
    #[must_use]
    pub fn is_closed(&self) -> bool {
        values::is_closed(self)
    }

    /// Whether every declared numeric and variable-length component has a finite bound.
    #[must_use]
    pub fn is_bounded(&self) -> bool {
        values::is_bounded(self)
    }

    pub fn require_bounded(&self, span: crate::ast::Span) -> Phase<()> {
        if self.is_bounded() {
            Ok(())
        } else {
            Err(vec![finding(
                Code::Unbounded,
                span,
                "bounds",
                "finite bounds",
            )])
        }
    }

    /// Maximum length of the canonical encoding `W` (Appendix F), in bytes.
    ///
    /// `None` means that the type is open, pending, or has no finite maximum.
    /// Arithmetic saturates at `u64::MAX` when the mathematical maximum is larger.
    /// Decoding defaults do not affect the admitted values and are ignored.
    #[must_use]
    pub fn max_encoded_len(&self) -> Option<u64> {
        encoded::max_len(self)
    }

    /// Test membership. Pattern failure is conservative here; use `try_contains` for diagnostics.
    #[must_use]
    pub fn contains(&self, value: &Value) -> bool {
        self.try_contains(value).unwrap_or(false)
    }

    pub fn try_contains(&self, value: &Value) -> Phase<bool> {
        values::contains(self, value)
    }

    /// Return the unique default value, if this type has one.
    #[must_use]
    pub fn default_value(&self) -> Option<Value> {
        self.checked_default_value().ok().flatten()
    }

    pub fn checked_default_value(&self) -> Phase<Option<Value>> {
        values::default_value(self)
    }
}

pub(crate) fn finding(code: Code, span: crate::ast::Span, rule: &str, need: &str) -> Finding {
    let mut result = Finding::new(code, span);
    result.rule = rule.to_owned();
    result.need = need.to_owned();
    result
}

pub(crate) fn unproved(span: crate::ast::Span, rule: &str) -> Vec<Finding> {
    vec![finding(Code::Unproved, span, rule, "a decidable type goal")]
}

pub(crate) fn type_error(span: crate::ast::Span, rule: &str) -> Vec<Finding> {
    vec![finding(
        Code::Type,
        span,
        rule,
        "a constraint on a compatible kind",
    )]
}

pub(crate) fn no_span() -> crate::ast::Span {
    crate::ast::Span { line: 0, column: 0 }
}
