//! Symbolic values and the facts used to prove things about them.
//!
//! A [`Sym`] contains only the part of a value that the proof rules can reason about. Float
//! intervals and regular languages stay behind the small provider traits below. An absent
//! provider or an unsupported operation produces [`Sym::Unknown`], never a guessed fact.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use crate::ast::{RelOp, Span};
use crate::diag::Code;
use crate::ty::Ty;

use super::lia::{Formula, Script, ScriptError, Sort, Term};
use super::solver::Answer;

/// A declared solver constant. Names are allocated only by [`Store`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    name: String,
    sort: Sort,
}

impl Symbol {
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub const fn sort(&self) -> Sort {
        self.sort
    }

    #[must_use]
    pub fn term(&self) -> Term {
        Term::name(self.name.clone())
    }

    #[must_use]
    pub fn formula(&self) -> Formula {
        Formula::name(self.name.clone())
    }
}

/// Inclusive integer bounds. `None` means that no sound bound is known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bounds {
    pub lo: Option<i64>,
    pub hi: Option<i64>,
}

impl Bounds {
    #[must_use]
    pub const fn new(lo: i64, hi: i64) -> Self {
        Self {
            lo: Some(lo),
            hi: Some(hi),
        }
    }

    #[must_use]
    pub const fn contains(self, value: i64) -> bool {
        let above = match self.lo {
            Some(lo) => value >= lo,
            None => true,
        };
        let below = match self.hi {
            Some(hi) => value <= hi,
            None => true,
        };
        above && below
    }
}

/// An integer or instant and its sound type bounds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntSym {
    pub symbol: Symbol,
    pub bounds: Bounds,
}

/// A Boolean solver variable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoolSym {
    pub symbol: Symbol,
}

/// A join of literals represented by one integer over a sorted domain.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Literal {
    Bool(bool),
    Int(i64),
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiteralSym {
    pub symbol: Symbol,
    /// Sorted and duplicate-free. Text members use the store's shared text numbering.
    pub values: Vec<Literal>,
}

/// Opaque, deterministic identity of an interval owned by a [`Store`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FloatRef(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FloatSym {
    pub interval: FloatRef,
}

/// Opaque, deterministic identity of a regular language owned by a [`Store`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextRef(pub u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextSym {
    pub length: Symbol,
    pub language: TextRef,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BytesSym {
    pub length: Symbol,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListSym {
    pub length: Symbol,
    /// One arbitrary item, not the symbols of every list position.
    pub item: Box<Sym>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DictSym {
    pub length: Symbol,
    pub key: Box<Sym>,
    pub value: Box<Sym>,
}

/// The symbols that matter for goals of one arbitrary Flow value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sym {
    Null,
    Unit,
    Int(IntSym),
    Instant(IntSym),
    Bool(BoolSym),
    Literal(LiteralSym),
    Float(FloatSym),
    Text(TextSym),
    Bytes(BytesSym),
    Record(BTreeMap<String, Sym>),
    Tuple(Vec<Sym>),
    List(ListSym),
    Dict(DictSym),
    Option {
        present: Symbol,
        payload: Box<Sym>,
    },
    Result {
        ok: Symbol,
        success: Box<Sym>,
        error: Box<Sym>,
    },
    Variant {
        alternative: Symbol,
        payloads: BTreeMap<String, Sym>,
    },
    /// No fact is asserted for this value.
    Unknown,
}

impl Sym {
    #[must_use]
    pub fn int(symbol: Symbol, bounds: Bounds) -> Self {
        Self::Int(IntSym { symbol, bounds })
    }

    #[must_use]
    pub fn bool(symbol: Symbol) -> Self {
        Self::Bool(BoolSym { symbol })
    }

    /// Visit every direct solver symbol in deterministic structural order.
    pub fn visit_symbols(&self, visit: &mut impl FnMut(&Symbol)) {
        match self {
            Self::Null | Self::Unit | Self::Unknown | Self::Float(_) => {}
            Self::Int(value) | Self::Instant(value) => visit(&value.symbol),
            Self::Bool(value) => visit(&value.symbol),
            Self::Literal(value) => visit(&value.symbol),
            Self::Text(value) => visit(&value.length),
            Self::Bytes(value) => visit(&value.length),
            Self::Record(fields) => {
                for value in fields.values() {
                    value.visit_symbols(visit);
                }
            }
            Self::Tuple(values) => {
                for value in values {
                    value.visit_symbols(visit);
                }
            }
            Self::List(value) => {
                visit(&value.length);
                value.item.visit_symbols(visit);
            }
            Self::Dict(value) => {
                visit(&value.length);
                value.key.visit_symbols(visit);
                value.value.visit_symbols(visit);
            }
            Self::Option { present, payload } => {
                visit(present);
                payload.visit_symbols(visit);
            }
            Self::Result { ok, success, error } => {
                visit(ok);
                success.visit_symbols(visit);
                error.visit_symbols(visit);
            }
            Self::Variant {
                alternative,
                payloads,
            } => {
                visit(alternative);
                for value in payloads.values() {
                    value.visit_symbols(visit);
                }
            }
        }
    }
}

/// A premise that may be asserted in a proof or liveness script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fact {
    formula: Formula,
}

impl Fact {
    #[must_use]
    pub const fn new(formula: Formula) -> Self {
        Self { formula }
    }

    #[must_use]
    pub const fn formula(&self) -> &Formula {
        &self.formula
    }
}

/// The non-LIA decision requested from an interval provider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntervalCondition {
    /// Endpoints are the exact binary64 bit patterns required by the float goal grammar.
    Within { lo: u64, hi: u64 },
    Nonzero,
    Finite,
}

/// The interface implemented by the float interval lane.
pub trait Interval {
    fn goal(&self, condition: IntervalCondition) -> Result<String, FactError>;
    fn compare(&self, op: RelOp, rhs: &dyn Interval) -> Option<bool>;
    fn narrow(
        &self,
        op: RelOp,
        rhs: &dyn Interval,
        when: bool,
    ) -> Option<Box<dyn Interval>>;
    fn is_empty(&self) -> Option<bool>;
}

/// The text constraints needed for a membership decision, independent of `pattern::Lang`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextConstraint {
    pub min_bytes: u64,
    pub max_bytes: Option<u64>,
    pub literals: Vec<String>,
    pub matches: Vec<String>,
    pub excludes: Vec<String>,
    pub order: Vec<(RelOp, String)>,
}

/// The interface implemented by the regular-language lane.
pub trait RegularLanguage {
    /// Return the automata goal, or `None` when length alone decides membership.
    fn membership_goal(&self, expected: &TextConstraint) -> Result<Option<String>, FactError>;
    fn compare(&self, op: RelOp, rhs: &dyn RegularLanguage) -> Option<bool>;
    fn narrow(
        &self,
        op: RelOp,
        rhs: &dyn RegularLanguage,
        when: bool,
    ) -> Option<Box<dyn RegularLanguage>>;
    fn is_empty(&self) -> Option<bool>;
}

/// Input to a registered built-in fact rule.
#[derive(Clone, Debug)]
pub struct BuiltinCall {
    pub name: &'static str,
    pub args: Vec<Sym>,
    pub result: Sym,
    pub expected: Option<Ty>,
    pub span: Span,
}

/// Hook through which the built-in lanes add only their specified facts.
pub trait BuiltinFacts {
    fn apply(&self, call: &BuiltinCall, store: &mut Store) -> Result<Sym, FactError>;
}

/// The decision body of a verification condition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GoalBody {
    /// The answer is `Unsat` for a proof and `Sat` for liveness or substance.
    Script(Script, Answer),
    Text(String),
    Float(String),
}

/// One verification condition, in the shape shared with the flow and discharge lanes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Goal {
    pub condition: Code,
    pub at: String,
    pub span: Span,
    pub field: String,
    pub rule: String,
    pub need: String,
    pub body: GoalBody,
}

/// Why a symbolic fact could not be constructed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FactError {
    Limit,
    DuplicateProvider(String),
    UnknownProvider(String),
    Unsupported,
    InvalidGoal(String),
    Script(ScriptError),
}

impl fmt::Display for FactError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Limit => f.write_str("symbolic fact limit exceeded"),
            Self::DuplicateProvider(name) => write!(f, "duplicate fact provider: {name}"),
            Self::UnknownProvider(name) => write!(f, "unknown fact provider: {name}"),
            Self::Unsupported => f.write_str("the proof rules do not express this fact"),
            Self::InvalidGoal(message) => write!(f, "invalid decision goal: {message}"),
            Self::Script(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for FactError {}

impl From<ScriptError> for FactError {
    fn from(error: ScriptError) -> Self {
        Self::Script(error)
    }
}

/// Deterministic symbol allocation, premises, external values and emitted goals.
#[derive(Default)]
pub struct Store {
    next: u64,
    symbols: Vec<Symbol>,
    facts: Vec<Fact>,
    goals: Vec<Goal>,
    intervals: BTreeMap<u64, Box<dyn Interval>>,
    languages: BTreeMap<u64, Box<dyn RegularLanguage>>,
    builtin_facts: BTreeMap<String, Arc<dyn BuiltinFacts>>,
}

impl fmt::Debug for Store {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Store")
            .field("next", &self.next)
            .field("symbols", &self.symbols)
            .field("facts", &self.facts)
            .field("goals", &self.goals)
            .field("intervals", &self.intervals.len())
            .field("languages", &self.languages.len())
            .field("builtin_facts", &self.builtin_facts.keys())
            .finish()
    }
}

impl Store {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Allocate `s0`, `s1`, ... in evaluation order.
    pub fn fresh(&mut self, sort: Sort) -> Result<Symbol, FactError> {
        let number = self.next;
        self.next = self.next.checked_add(1).ok_or(FactError::Limit)?;
        let symbol = Symbol {
            name: format!("s{number}"),
            sort,
        };
        self.symbols.push(symbol.clone());
        Ok(symbol)
    }

    pub fn integer(&mut self, bounds: Bounds) -> Result<Sym, FactError> {
        Ok(Sym::int(self.fresh(Sort::Int)?, bounds))
    }

    pub fn boolean(&mut self) -> Result<Sym, FactError> {
        Ok(Sym::bool(self.fresh(Sort::Bool)?))
    }

    pub fn add_interval(&mut self, interval: Box<dyn Interval>) -> Result<Sym, FactError> {
        let id = self.next;
        self.next = self.next.checked_add(1).ok_or(FactError::Limit)?;
        self.intervals.insert(id, interval);
        Ok(Sym::Float(FloatSym {
            interval: FloatRef(id),
        }))
    }

    pub fn add_language(
        &mut self,
        length_bounds: Bounds,
        language: Box<dyn RegularLanguage>,
    ) -> Result<Sym, FactError> {
        let id = self.next;
        self.next = self.next.checked_add(1).ok_or(FactError::Limit)?;
        let length = self.fresh(Sort::Int)?;
        self.assert_bounds(&length, length_bounds)?;
        self.languages.insert(id, language);
        Ok(Sym::Text(TextSym {
            length,
            language: TextRef(id),
        }))
    }

    pub fn register_builtin(
        &mut self,
        name: &'static str,
        provider: Arc<dyn BuiltinFacts>,
    ) -> Result<(), FactError> {
        if self.builtin_facts.contains_key(name) {
            return Err(FactError::DuplicateProvider(name.to_owned()));
        }
        self.builtin_facts.insert(name.to_owned(), provider);
        Ok(())
    }

    /// Apply a registered rule. An unknown rule is an error, not permission to invent facts.
    pub fn apply_builtin(&mut self, call: &BuiltinCall) -> Result<Sym, FactError> {
        let provider = Arc::clone(
            self.builtin_facts
                .get(call.name)
                .ok_or_else(|| FactError::UnknownProvider(call.name.to_owned()))?,
        );
        provider.apply(call, self)
    }

    pub fn assert_fact(&mut self, fact: Fact) {
        self.facts.push(fact);
    }

    pub fn assert_formula(&mut self, formula: Formula) {
        self.assert_fact(Fact::new(formula));
    }

    /// Assert both inclusive bounds when they are known.
    pub fn assert_bounds(&mut self, symbol: &Symbol, bounds: Bounds) -> Result<(), FactError> {
        if symbol.sort() != Sort::Int {
            return Err(FactError::Unsupported);
        }
        if let Some(lo) = bounds.lo {
            self.assert_formula(Formula::Ge(symbol.term(), integer(lo)));
        }
        if let Some(hi) = bounds.hi {
            self.assert_formula(Formula::Le(symbol.term(), integer(hi)));
        }
        Ok(())
    }

    pub fn interval(&self, reference: FloatRef) -> Option<&dyn Interval> {
        self.intervals
            .get(&reference.0)
            .map(std::convert::AsRef::as_ref)
    }

    pub fn language(&self, reference: TextRef) -> Option<&dyn RegularLanguage> {
        self.languages
            .get(&reference.0)
            .map(std::convert::AsRef::as_ref)
    }

    pub fn emit(&mut self, goal: Goal) {
        self.goals.push(goal);
    }

    #[must_use]
    pub fn goals(&self) -> &[Goal] {
        &self.goals
    }

    #[must_use]
    pub fn facts(&self) -> &[Fact] {
        &self.facts
    }

    #[must_use]
    pub fn symbols(&self) -> &[Symbol] {
        &self.symbols
    }

    /// Build a closed script. Proofs negate the conclusion; sat goals assert it.
    pub fn script(&self, conclusion: Formula, answer: Answer) -> Result<Script, FactError> {
        let mut script = Script::new();
        for symbol in &self.symbols {
            script.declare(symbol.name.clone(), symbol.sort())?;
        }
        for fact in &self.facts {
            script.assert(fact.formula().clone())?;
        }
        let final_formula = match answer {
            Answer::Unsat => Formula::negate(conclusion),
            Answer::Sat => conclusion,
        };
        script.assert(final_formula)?;
        Ok(script)
    }

    #[must_use]
    pub fn take_goals(&mut self) -> Vec<Goal> {
        std::mem::take(&mut self.goals)
    }
}

/// Convert an `i64` without an unsigned cast, including `i64::MIN`.
#[must_use]
pub fn integer(value: i64) -> Term {
    if value < 0 {
        Term::Neg(value.unsigned_abs())
    } else {
        Term::Natural(value.unsigned_abs())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_scripts_are_deterministic() -> Result<(), FactError> {
        let mut first = Store::new();
        let x = first.fresh(Sort::Int)?;
        first.assert_bounds(&x, Bounds::new(-2, 3))?;
        let proof = first.script(Formula::Gt(x.term(), integer(-3)), Answer::Unsat)?;
        let mut second = Store::new();
        let y = second.fresh(Sort::Int)?;
        second.assert_bounds(&y, Bounds::new(-2, 3))?;
        let other = second.script(Formula::Gt(y.term(), integer(-3)), Answer::Unsat)?;
        assert_eq!(x.name(), "s0");
        assert_eq!(proof.text()?, other.text()?);
        assert!(proof.text()?.contains("(assert (not (> s0 (- 3))))"));
        Ok(())
    }

    #[test]
    fn sat_goals_assert_rather_than_negate() -> Result<(), FactError> {
        let mut store = Store::new();
        let condition = store.fresh(Sort::Bool)?;
        let script = store.script(condition.formula(), Answer::Sat)?;
        assert!(script.text()?.contains("(assert s0)\n(check-sat)"));
        Ok(())
    }

    #[test]
    fn minimum_integer_has_an_exact_term() {
        assert_eq!(integer(i64::MIN).to_string(), "(- 9223372036854775808)");
        assert_eq!(integer(0).to_string(), "0");
    }

    #[test]
    fn duplicate_builtin_providers_are_refused() -> Result<(), FactError> {
        struct Provider;
        impl BuiltinFacts for Provider {
            fn apply(&self, call: &BuiltinCall, _store: &mut Store) -> Result<Sym, FactError> {
                Ok(call.result.clone())
            }
        }
        let mut store = Store::new();
        store.register_builtin("example", Arc::new(Provider))?;
        assert_eq!(
            store.register_builtin("example", Arc::new(Provider)),
            Err(FactError::DuplicateProvider("example".to_owned()))
        );
        Ok(())
    }
}
