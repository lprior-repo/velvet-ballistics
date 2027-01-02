//! Deterministic QF_LIA script construction.
//!
//! The spelling here is part of the checker identity. Goal generation deliberately lives in
//! another module: these types only describe and print already generated goals.

use sha2::{Digest, Sha256};
use std::fmt::{self, Write as _};

/// The fixed option prefix required by "Determinism".
pub const OPTIONS: &str = concat!(
    "(set-option :auto_config false)\n",
    "(set-option :smt.random_seed 0)\n",
    "(set-option :sat.random_seed 0)\n",
    "(set-option :parallel.enable false)\n",
    "(set-option :timeout 4294967295)\n",
    "(set-option :rlimit 20000000)\n",
);

/// An invalid declaration or formula in a script builder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScriptError {
    InvalidName,
    DuplicateName,
    EmptyOperator,
    NonAscii,
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidName => "invalid SMT-LIB symbol",
            Self::DuplicateName => "duplicate SMT-LIB symbol",
            Self::EmptyOperator => "operator needs at least one argument",
            Self::NonAscii => "script is not ASCII",
        })
    }
}

impl std::error::Error for ScriptError {}

/// A linear integer term. `Neg(n)` always prints `(- n)`, including for zero.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Term {
    Natural(u64),
    Neg(u64),
    Name(String),
    Add(Vec<Term>),
    Sub(Box<Term>, Box<Term>),
    Mul {
        negative: bool,
        magnitude: u64,
        term: Box<Term>,
    },
}

impl Term {
    #[must_use]
    pub fn name(name: impl Into<String>) -> Self {
        Self::Name(name.into())
    }

    #[must_use]
    pub fn add(terms: Vec<Self>) -> Self {
        Self::Add(terms)
    }

    #[must_use]
    pub fn minus(left: Self, right: Self) -> Self {
        Self::Sub(Box::new(left), Box::new(right))
    }

    #[must_use]
    pub fn mul(magnitude: u64, term: Self) -> Self {
        Self::Mul {
            negative: false,
            magnitude,
            term: Box::new(term),
        }
    }

    #[must_use]
    pub fn neg_mul(magnitude: u64, term: Self) -> Self {
        Self::Mul {
            negative: true,
            magnitude,
            term: Box::new(term),
        }
    }

    fn write_to(&self, out: &mut String) -> fmt::Result {
        match self {
            Self::Natural(n) => write!(out, "{n}"),
            Self::Neg(n) => write!(out, "(- {n})"),
            Self::Name(name) => out.write_str(name),
            Self::Add(terms) => write_list(out, "+", terms),
            Self::Sub(left, right) => {
                out.write_str("(- ")?;
                left.write_to(out)?;
                out.write_char(' ')?;
                right.write_to(out)?;
                out.write_char(')')
            }
            Self::Mul {
                negative,
                magnitude,
                term,
            } => {
                out.write_str("(* ")?;
                if *negative {
                    write!(out, "(- {magnitude})")?;
                } else {
                    write!(out, "{magnitude}")?;
                }
                out.write_char(' ')?;
                term.write_to(out)?;
                out.write_char(')')
            }
        }
    }

    fn validate(&self) -> Result<(), ScriptError> {
        match self {
            Self::Natural(_) | Self::Neg(_) => Ok(()),
            Self::Name(name) => valid_name(name),
            Self::Add(terms) => {
                if terms.is_empty() {
                    return Err(ScriptError::EmptyOperator);
                }
                validate_all(terms)
            }
            Self::Sub(left, right) => {
                left.validate()?;
                right.validate()
            }
            Self::Mul { term, .. } => term.validate(),
        }
    }
}

impl fmt::Display for Term {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        self.write_to(&mut out)?;
        f.write_str(&out)
    }
}

/// A Boolean formula in the restricted script grammar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Formula {
    True,
    False,
    Name(String),
    Not(Box<Self>),
    And(Vec<Self>),
    Or(Vec<Self>),
    Implies(Box<Self>, Box<Self>),
    Le(Term, Term),
    Lt(Term, Term),
    Ge(Term, Term),
    Gt(Term, Term),
    Eq(Term, Term),
}

impl Formula {
    #[must_use]
    pub fn name(name: impl Into<String>) -> Self {
        Self::Name(name.into())
    }

    #[must_use]
    pub fn negate(formula: Self) -> Self {
        Self::Not(Box::new(formula))
    }

    #[must_use]
    pub fn and(formulas: Vec<Self>) -> Self {
        Self::And(formulas)
    }

    #[must_use]
    pub fn or(formulas: Vec<Self>) -> Self {
        Self::Or(formulas)
    }

    #[must_use]
    pub fn implies(left: Self, right: Self) -> Self {
        Self::Implies(Box::new(left), Box::new(right))
    }

    fn write_to(&self, out: &mut String) -> fmt::Result {
        match self {
            Self::True => out.write_str("true"),
            Self::False => out.write_str("false"),
            Self::Name(name) => out.write_str(name),
            Self::Not(inner) => write_unary(out, "not", inner),
            Self::And(items) => write_formulas(out, "and", items),
            Self::Or(items) => write_formulas(out, "or", items),
            Self::Implies(left, right) => write_binary_formula(out, "=>", left, right),
            Self::Le(left, right) => write_comparison(out, "<=", left, right),
            Self::Lt(left, right) => write_comparison(out, "<", left, right),
            Self::Ge(left, right) => write_comparison(out, ">=", left, right),
            Self::Gt(left, right) => write_comparison(out, ">", left, right),
            Self::Eq(left, right) => write_comparison(out, "=", left, right),
        }
    }

    fn validate(&self) -> Result<(), ScriptError> {
        match self {
            Self::True | Self::False => Ok(()),
            Self::Name(name) => valid_name(name),
            Self::Not(inner) => inner.validate(),
            Self::And(items) | Self::Or(items) => {
                if items.is_empty() {
                    return Err(ScriptError::EmptyOperator);
                }
                validate_all(items)
            }
            Self::Implies(left, right) => {
                left.validate()?;
                right.validate()
            }
            Self::Le(left, right)
            | Self::Lt(left, right)
            | Self::Ge(left, right)
            | Self::Gt(left, right)
            | Self::Eq(left, right) => {
                left.validate()?;
                right.validate()
            }
        }
    }
}

impl fmt::Display for Formula {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        self.write_to(&mut out)?;
        f.write_str(&out)
    }
}

/// The sort of a declared constant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Int,
    Bool,
}

impl fmt::Display for Sort {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Int => "Int",
            Self::Bool => "Bool",
        })
    }
}

/// One declaration, retained in insertion order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declaration {
    pub name: String,
    pub sort: Sort,
}

/// A closed goal script. Assertions retain their insertion order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Script {
    declarations: Vec<Declaration>,
    assertions: Vec<Formula>,
}

impl Script {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn declare(&mut self, name: impl Into<String>, sort: Sort) -> Result<(), ScriptError> {
        let name = name.into();
        valid_name(&name)?;
        if self.declarations.iter().any(|item| item.name == name) {
            return Err(ScriptError::DuplicateName);
        }
        self.declarations.push(Declaration { name, sort });
        Ok(())
    }

    pub fn assert(&mut self, formula: Formula) -> Result<(), ScriptError> {
        formula.validate()?;
        self.assertions.push(formula);
        Ok(())
    }

    #[must_use]
    pub fn declarations(&self) -> &[Declaration] {
        &self.declarations
    }

    #[must_use]
    pub fn assertions(&self) -> &[Formula] {
        &self.assertions
    }

    /// Print exactly the bytes sent to Z3, including the final newline.
    pub fn text(&self) -> Result<String, ScriptError> {
        self.render(false)
    }

    /// Print the second script used only to obtain a candidate sat model.
    pub fn model_text(&self) -> Result<String, ScriptError> {
        self.render(true)
    }

    fn render(&self, model: bool) -> Result<String, ScriptError> {
        let mut out = String::from(OPTIONS);
        if model {
            out.push_str("(set-option :produce-models true)\n");
        }
        out.push_str("(set-logic QF_LIA)\n");
        for declaration in &self.declarations {
            writeln!(
                out,
                "(declare-const {} {})",
                declaration.name, declaration.sort
            )
            .map_err(|_| ScriptError::NonAscii)?;
        }
        for assertion in &self.assertions {
            assertion.validate()?;
            out.push_str("(assert ");
            assertion
                .write_to(&mut out)
                .map_err(|_| ScriptError::NonAscii)?;
            out.push_str(")\n");
        }
        out.push_str("(check-sat)\n");
        if model {
            out.push_str("(get-value (");
            for (index, declaration) in self.declarations.iter().enumerate() {
                if index != 0 {
                    out.push(' ');
                }
                out.push_str(&declaration.name);
            }
            out.push_str("))\n");
        }
        if !out.is_ascii() {
            return Err(ScriptError::NonAscii);
        }
        Ok(out)
    }

    pub fn digest_bytes(&self) -> Result<[u8; 32], ScriptError> {
        let text = self.text()?;
        Ok(Sha256::digest(text.as_bytes()).into())
    }

    /// Lowercase hexadecimal SHA-256 of the exact script bytes.
    pub fn digest(&self) -> Result<String, ScriptError> {
        let bytes = self.digest_bytes()?;
        let mut out = String::with_capacity(64);
        for byte in bytes {
            write!(out, "{byte:02x}").map_err(|_| ScriptError::NonAscii)?;
        }
        Ok(out)
    }
}

fn valid_name(name: &str) -> Result<(), ScriptError> {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return Err(ScriptError::InvalidName);
    };
    if !first.is_ascii_alphabetic() && first != '_' {
        return Err(ScriptError::InvalidName);
    }
    if chars.any(|c| !c.is_ascii_alphanumeric() && !matches!(c, '_' | '-' | '.')) {
        return Err(ScriptError::InvalidName);
    }
    Ok(())
}

fn validate_all<T>(items: &[T]) -> Result<(), ScriptError>
where
    T: Validate,
{
    for item in items {
        item.validate()?;
    }
    Ok(())
}

trait Validate {
    fn validate(&self) -> Result<(), ScriptError>;
}

impl Validate for Term {
    fn validate(&self) -> Result<(), ScriptError> {
        Term::validate(self)
    }
}

impl Validate for Formula {
    fn validate(&self) -> Result<(), ScriptError> {
        Formula::validate(self)
    }
}

fn write_list(out: &mut String, operator: &str, terms: &[Term]) -> fmt::Result {
    write!(out, "({operator}")?;
    for term in terms {
        out.push(' ');
        term.write_to(out)?;
    }
    out.write_char(')')
}

fn write_formulas(out: &mut String, operator: &str, formulas: &[Formula]) -> fmt::Result {
    write!(out, "({operator}")?;
    for formula in formulas {
        out.push(' ');
        formula.write_to(out)?;
    }
    out.write_char(')')
}

fn write_unary(out: &mut String, operator: &str, formula: &Formula) -> fmt::Result {
    write!(out, "({operator} ")?;
    formula.write_to(out)?;
    out.write_char(')')
}

fn write_binary_formula(
    out: &mut String,
    operator: &str,
    left: &Formula,
    right: &Formula,
) -> fmt::Result {
    write!(out, "({operator} ")?;
    left.write_to(out)?;
    out.push(' ');
    right.write_to(out)?;
    out.write_char(')')
}

fn write_comparison(out: &mut String, operator: &str, left: &Term, right: &Term) -> fmt::Result {
    write!(out, "({operator} ")?;
    left.write_to(out)?;
    out.push(' ');
    right.write_to(out)?;
    out.write_char(')')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn must<T, E>(result: Result<T, E>) -> T {
        match result {
            Ok(value) => value,
            Err(_) => std::process::abort(),
        }
    }

    #[test]
    fn prints_spec_options_and_formulas_exactly() {
        let mut script = Script::new();
        must(script.declare("x", Sort::Int));
        must(script.declare("ok", Sort::Bool));
        must(script.assert(Formula::And(vec![
            Formula::Ge(Term::name("x"), Term::Natural(0)),
            Formula::Lt(Term::name("x"), Term::Natural(10)),
            Formula::Eq(
                Term::add(vec![Term::mul(2, Term::name("x")), Term::Natural(1)]),
                Term::Natural(7),
            ),
            Formula::implies(Formula::name("ok"), Formula::negate(Formula::False)),
        ])));
        let expected = concat!(
            "(set-option :auto_config false)\n",
            "(set-option :smt.random_seed 0)\n",
            "(set-option :sat.random_seed 0)\n",
            "(set-option :parallel.enable false)\n",
            "(set-option :timeout 4294967295)\n",
            "(set-option :rlimit 20000000)\n",
            "(set-logic QF_LIA)\n",
            "(declare-const x Int)\n",
            "(declare-const ok Bool)\n",
            "(assert (and (>= x 0) (< x 10) (= (+ (* 2 x) 1) 7) (=> ok (not false))))\n",
            "(check-sat)\n",
        );
        assert_eq!(must(script.text()), expected);
        assert!(must(script.text()).is_ascii());
    }

    #[test]
    fn model_script_adds_option_and_get_value() {
        let mut script = Script::new();
        must(script.declare("x", Sort::Int));
        must(script.declare("b", Sort::Bool));
        must(script.assert(Formula::Gt(Term::name("x"), Term::Natural(0))));
        let text = must(script.model_text());
        assert!(text.contains("(set-option :produce-models true)\n(set-logic QF_LIA)"));
        assert!(text.ends_with("(check-sat)\n(get-value (x b))\n"));
    }

    #[test]
    fn digest_is_sha256_of_exact_bytes() {
        let script = Script::new();
        assert_eq!(
            must(script.digest()),
            "facb974cf48ac2cdc276c3f703a660e28ff33ecab20f9cbc05f7eb52518c9e9f"
        );
    }

    #[test]
    fn refuses_bad_names_duplicates_and_empty_operators() {
        let mut script = Script::new();
        assert_eq!(
            script.declare("x)\n(assert true", Sort::Int),
            Err(ScriptError::InvalidName)
        );
        must(script.declare("x", Sort::Int));
        assert_eq!(
            script.declare("x", Sort::Bool),
            Err(ScriptError::DuplicateName)
        );
        assert_eq!(
            script.assert(Formula::And(Vec::new())),
            Err(ScriptError::EmptyOperator)
        );
        assert_eq!(
            script.assert(Formula::Le(Term::Add(Vec::new()), Term::Natural(0))),
            Err(ScriptError::EmptyOperator)
        );
    }

    #[test]
    fn prints_negative_coefficients_and_subtraction() {
        let term = Term::minus(Term::neg_mul(3, Term::name("x")), Term::Neg(2));
        assert_eq!(term.to_string(), "(- (* (- 3) x) (- 2))");
    }
}
