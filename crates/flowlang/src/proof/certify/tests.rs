//! Independent certificate checks and generated agreement tests.
//!
//! This module deliberately does not call the generator's search, normalization,
//! rational arithmetic, or formula simplifier. It parses the emitted certificate,
//! reconstructs path premises directly from the script, and evaluates terms again.

use super::CertError;
use crate::proof::lia::{Formula, Script, Sort, Term};
use crate::proof::solver::{self, Answer};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

const WATCHDOG: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq)]
enum SExpr {
    Atom(String),
    List(Vec<Self>),
}

#[derive(Clone, Debug)]
enum CheckNode {
    Leaf(Vec<(usize, i128)>),
    Bool(String, Box<Self>, Box<Self>),
    Le(usize, Box<Self>, Box<Self>),
    Int(String, i128, Box<Self>, Box<Self>),
}

#[derive(Clone, Debug, Default)]
struct Path {
    booleans: BTreeMap<String, bool>,
    comparisons: BTreeMap<usize, bool>,
    integers: Vec<(String, i128, bool)>,
}

#[track_caller]
fn must<T, E: std::fmt::Debug>(result: Result<T, E>) -> T {
    match result {
        Ok(value) => value,
        Err(error) => {
            eprintln!(
                "certificate test failure at {}: {error:?}",
                std::panic::Location::caller()
            );
            std::process::abort();
        }
    }
}

fn parse(input: &str) -> Result<Vec<SExpr>, ()> {
    let mut parser = Parser {
        bytes: input.as_bytes(),
        position: 0,
    };
    let result = parser.roots()?;
    parser.space();
    if parser.position == parser.bytes.len() {
        Ok(result)
    } else {
        Err(())
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self
            .bytes
            .get(self.position)
            .is_some_and(u8::is_ascii_whitespace)
        {
            self.position = self.position.saturating_add(1);
        }
    }

    fn roots(&mut self) -> Result<Vec<SExpr>, ()> {
        let mut result = Vec::new();
        loop {
            self.space();
            match self.bytes.get(self.position) {
                None => return Ok(result),
                Some(b')') => return Err(()),
                Some(_) => result.push(self.node()?),
            }
        }
    }

    fn node(&mut self) -> Result<SExpr, ()> {
        self.space();
        match self.bytes.get(self.position) {
            Some(b'(') => self.list(),
            Some(b')') | None => Err(()),
            Some(_) => self.atom(),
        }
    }

    fn atom(&mut self) -> Result<SExpr, ()> {
        let start = self.position;
        while self.bytes.get(self.position).is_some_and(|byte| {
            byte.is_ascii() && !byte.is_ascii_whitespace() && !matches!(byte, b'(' | b')')
        }) {
            self.position = self.position.saturating_add(1);
        }
        if self.position == start {
            return Err(());
        }
        let text = self.bytes.get(start..self.position).ok_or(())?;
        let text = std::str::from_utf8(text).map_err(|_| ())?;
        Ok(SExpr::Atom(text.to_owned()))
    }

    fn list(&mut self) -> Result<SExpr, ()> {
        self.position = self.position.checked_add(1).ok_or(())?;
        let mut result = Vec::new();
        loop {
            self.space();
            match self.bytes.get(self.position) {
                Some(b')') => {
                    self.position = self.position.checked_add(1).ok_or(())?;
                    return Ok(SExpr::List(result));
                }
                None => return Err(()),
                Some(_) => result.push(self.node()?),
            }
        }
    }
}

fn fields(node: &SExpr) -> Result<&[SExpr], ()> {
    match node {
        SExpr::List(fields) => Ok(fields),
        SExpr::Atom(_) => Err(()),
    }
}

fn atom(node: &SExpr) -> Result<&str, ()> {
    match node {
        SExpr::Atom(value) => Ok(value),
        SExpr::List(_) => Err(()),
    }
}

fn exactly(fields: &[SExpr], length: usize) -> Result<&[SExpr], ()> {
    if fields.len() == length {
        Ok(fields)
    } else {
        Err(())
    }
}

fn parse_tree(input: &str) -> Result<CheckNode, ()> {
    let mut roots = parse(input)?.into_iter();
    let root = roots.next().ok_or(())?;
    if roots.next().is_some() {
        return Err(());
    }
    let fields = exactly(fields(&root)?, 2)?;
    if atom(fields.first().ok_or(())?)? != "tree" {
        return Err(());
    }
    parse_check_node(fields.get(1).ok_or(())?)
}

fn parse_check_node(node: &SExpr) -> Result<CheckNode, ()> {
    let parts = fields(node)?;
    let kind = atom(parts.first().ok_or(())?)?;
    match kind {
        "leaf" => {
            let mut weights = Vec::new();
            let mut references = BTreeSet::new();
            for entry in parts.iter().skip(1) {
                let pair = exactly(fields(entry)?, 2)?;
                let reference = atom(pair.first().ok_or(())?)?
                    .parse::<usize>()
                    .map_err(|_| ())?;
                let weight = parse_integer(pair.get(1).ok_or(())?)?;
                if weight <= 0 || !references.insert(reference) {
                    return Err(());
                }
                weights.push((reference, weight));
            }
            if weights.is_empty() {
                return Err(());
            }
            Ok(CheckNode::Leaf(weights))
        }
        "bool" => {
            let parts = exactly(parts, 4)?;
            Ok(CheckNode::Bool(
                atom(parts.get(1).ok_or(())?)?.to_owned(),
                Box::new(parse_check_node(parts.get(2).ok_or(())?)?),
                Box::new(parse_check_node(parts.get(3).ok_or(())?)?),
            ))
        }
        "le" => {
            let parts = exactly(parts, 4)?;
            Ok(CheckNode::Le(
                atom(parts.get(1).ok_or(())?)?
                    .parse::<usize>()
                    .map_err(|_| ())?,
                Box::new(parse_check_node(parts.get(2).ok_or(())?)?),
                Box::new(parse_check_node(parts.get(3).ok_or(())?)?),
            ))
        }
        "int" => {
            let parts = exactly(parts, 5)?;
            Ok(CheckNode::Int(
                atom(parts.get(1).ok_or(())?)?.to_owned(),
                parse_integer(parts.get(2).ok_or(())?)?,
                Box::new(parse_check_node(parts.get(3).ok_or(())?)?),
                Box::new(parse_check_node(parts.get(4).ok_or(())?)?),
            ))
        }
        _ => Err(()),
    }
}

fn parse_integer(node: &SExpr) -> Result<i128, ()> {
    match node {
        SExpr::Atom(text) => {
            parse_nonnegative(text).and_then(|value| i128::try_from(value).map_err(|_| ()))
        }
        SExpr::List(parts) => {
            let parts = exactly(parts, 2)?;
            if atom(parts.first().ok_or(())?)? != "-" {
                return Err(());
            }
            let magnitude = parse_nonnegative(atom(parts.get(1).ok_or(())?)?)?;
            if magnitude == i128::MIN.unsigned_abs() {
                Ok(i128::MIN)
            } else {
                i128::try_from(magnitude)
                    .map_err(|_| ())?
                    .checked_neg()
                    .ok_or(())
            }
        }
    }
}

fn parse_nonnegative(text: &str) -> Result<u128, ()> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(());
    }
    text.parse::<u128>().map_err(|_| ())
}

/// A separate linear representation used only by this checker.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Row {
    constant: i128,
    coefficients: BTreeMap<String, i128>,
}

impl Row {
    fn scaled_added(
        left: &Self,
        left_scale: i128,
        right: &Self,
        right_scale: i128,
    ) -> Result<Self, ()> {
        let mut result = Self {
            constant: left
                .constant
                .checked_mul(left_scale)
                .ok_or(())?
                .checked_add(right.constant.checked_mul(right_scale).ok_or(())?)
                .ok_or(())?,
            coefficients: BTreeMap::new(),
        };
        let names: BTreeSet<&String> = left
            .coefficients
            .keys()
            .chain(right.coefficients.keys())
            .collect();
        for name in names {
            let a = left.coefficients.get(name).copied().unwrap_or(0);
            let b = right.coefficients.get(name).copied().unwrap_or(0);
            let value = a
                .checked_mul(left_scale)
                .ok_or(())?
                .checked_add(b.checked_mul(right_scale).ok_or(())?)
                .ok_or(())?;
            if value != 0 {
                result.coefficients.insert(name.clone(), value);
            }
        }
        Ok(result)
    }

    fn evaluate(&self, values: &BTreeMap<String, i128>) -> Result<i128, ()> {
        let mut result = self.constant;
        for (name, coefficient) in &self.coefficients {
            let value = values.get(name).ok_or(())?;
            result = result
                .checked_add(coefficient.checked_mul(*value).ok_or(())?)
                .ok_or(())?;
        }
        Ok(result)
    }
}

fn term_row(term: &Term) -> Result<Row, ()> {
    match term {
        Term::Natural(value) => Ok(Row {
            constant: i128::from(*value),
            coefficients: BTreeMap::new(),
        }),
        Term::Neg(value) => Ok(Row {
            constant: i128::from(*value).checked_neg().ok_or(())?,
            coefficients: BTreeMap::new(),
        }),
        Term::Name(name) => {
            let mut coefficients = BTreeMap::new();
            coefficients.insert(name.clone(), 1);
            Ok(Row {
                constant: 0,
                coefficients,
            })
        }
        Term::Add(terms) => {
            let mut result = Row::default();
            for term in terms {
                result = Row::scaled_added(&result, 1, &term_row(term)?, 1)?;
            }
            Ok(result)
        }
        Term::Sub(left, right) => Row::scaled_added(&term_row(left)?, 1, &term_row(right)?, -1),
        Term::Mul {
            negative,
            magnitude,
            term,
        } => {
            let scale = i128::from(*magnitude);
            let scale = if *negative {
                scale.checked_neg().ok_or(())?
            } else {
                scale
            };
            Row::scaled_added(&Row::default(), 0, &term_row(term)?, scale)
        }
    }
}

fn difference(left: &Term, right: &Term) -> Result<Row, ()> {
    Row::scaled_added(&term_row(left)?, 1, &term_row(right)?, -1)
}

fn comparison_rows(formula: &Formula, output: &mut Vec<Row>) -> Result<(), ()> {
    match formula {
        Formula::True | Formula::False | Formula::Name(_) => Ok(()),
        Formula::Not(inner) => comparison_rows(inner, output),
        Formula::And(items) | Formula::Or(items) => {
            for item in items {
                comparison_rows(item, output)?;
            }
            Ok(())
        }
        Formula::Implies(left, right) => {
            comparison_rows(left, output)?;
            comparison_rows(right, output)
        }
        Formula::Le(left, right) => push_row(difference(left, right)?, output),
        Formula::Lt(left, right) => push_row(
            Row::scaled_added(&difference(left, right)?, 1, &constant_row(1), 1)?,
            output,
        ),
        Formula::Ge(left, right) => push_row(difference(right, left)?, output),
        Formula::Gt(left, right) => push_row(
            Row::scaled_added(&difference(right, left)?, 1, &constant_row(1), 1)?,
            output,
        ),
        Formula::Eq(left, right) => {
            push_row(difference(left, right)?, output)?;
            push_row(difference(right, left)?, output)
        }
    }
}

fn constant_row(value: i128) -> Row {
    Row {
        constant: value,
        coefficients: BTreeMap::new(),
    }
}

fn push_row(row: Row, output: &mut Vec<Row>) -> Result<(), ()> {
    if !output.contains(&row) {
        output.push(row);
    }
    Ok(())
}

fn all_rows(script: &Script) -> Result<Vec<Row>, ()> {
    let mut result = Vec::new();
    for assertion in script.assertions() {
        comparison_rows(assertion, &mut result)?;
    }
    Ok(result)
}

fn negate_row(row: &Row) -> Result<Row, ()> {
    Row::scaled_added(row, -1, &constant_row(1), 1)
}

fn integer_row(name: &str, bound: i128, low: bool) -> Result<Row, ()> {
    let mut coefficients = BTreeMap::new();
    coefficients.insert(name.to_owned(), if low { 1 } else { -1 });
    Ok(Row {
        constant: if low {
            bound.checked_neg().ok_or(())?
        } else {
            bound.checked_add(1).ok_or(())?
        },
        coefficients,
    })
}

fn formula_value(formula: &Formula, rows: &[Row], path: &Path) -> Result<Option<bool>, ()> {
    match formula {
        Formula::True => Ok(Some(true)),
        Formula::False => Ok(Some(false)),
        Formula::Name(name) => Ok(path.booleans.get(name).copied()),
        Formula::Not(inner) => Ok(formula_value(inner, rows, path)?.map(|value| !value)),
        Formula::And(items) => {
            let mut unknown = false;
            for item in items {
                match formula_value(item, rows, path)? {
                    Some(false) => return Ok(Some(false)),
                    Some(true) => {}
                    None => unknown = true,
                }
            }
            Ok(if unknown { None } else { Some(true) })
        }
        Formula::Or(items) => {
            let mut unknown = false;
            for item in items {
                match formula_value(item, rows, path)? {
                    Some(true) => return Ok(Some(true)),
                    Some(false) => {}
                    None => unknown = true,
                }
            }
            Ok(if unknown { None } else { Some(false) })
        }
        Formula::Implies(left, right) => {
            let formula = Formula::Or(vec![
                Formula::Not(Box::new(left.as_ref().clone())),
                right.as_ref().clone(),
            ]);
            formula_value(&formula, rows, path)
        }
        Formula::Le(left, right) => comparison_value(&difference(left, right)?, rows, path),
        Formula::Lt(left, right) => comparison_value(
            &Row::scaled_added(&difference(left, right)?, 1, &constant_row(1), 1)?,
            rows,
            path,
        ),
        Formula::Ge(left, right) => comparison_value(&difference(right, left)?, rows, path),
        Formula::Gt(left, right) => comparison_value(
            &Row::scaled_added(&difference(right, left)?, 1, &constant_row(1), 1)?,
            rows,
            path,
        ),
        Formula::Eq(left, right) => {
            let forward = comparison_value(&difference(left, right)?, rows, path)?;
            let backward = comparison_value(&difference(right, left)?, rows, path)?;
            match (forward, backward) {
                (Some(false), _) | (_, Some(false)) => Ok(Some(false)),
                (Some(true), Some(true)) => Ok(Some(true)),
                _ => Ok(None),
            }
        }
    }
}

fn comparison_value(row: &Row, rows: &[Row], path: &Path) -> Result<Option<bool>, ()> {
    let index = rows
        .iter()
        .position(|candidate| candidate == row)
        .ok_or(())?;
    Ok(path.comparisons.get(&index).copied())
}

fn check_node(script: &Script, node: &CheckNode, path: &mut Path) -> Result<(), ()> {
    match node {
        CheckNode::Bool(name, positive, negative) => {
            if !declared(script, name, Sort::Bool) || path.booleans.contains_key(name) {
                return Err(());
            }
            path.booleans.insert(name.clone(), true);
            check_node(script, positive, path)?;
            path.booleans.insert(name.clone(), false);
            check_node(script, negative, path)?;
            path.booleans.remove(name);
        }
        CheckNode::Le(index, positive, negative) => {
            let rows = all_rows(script)?;
            if rows.get(*index).is_none() || path.comparisons.contains_key(index) {
                return Err(());
            }
            path.comparisons.insert(*index, true);
            check_node(script, positive, path)?;
            path.comparisons.insert(*index, false);
            check_node(script, negative, path)?;
            path.comparisons.remove(index);
        }
        CheckNode::Int(name, bound, low, high) => {
            if !declared(script, name, Sort::Int)
                || path.integers.iter().any(|(other, _, _)| other == name)
            {
                return Err(());
            }
            path.integers.push((name.clone(), *bound, true));
            check_node(script, low, path)?;
            path.integers.pop();
            path.integers.push((name.clone(), *bound, false));
            check_node(script, high, path)?;
            path.integers.pop();
        }
        CheckNode::Leaf(weights) => check_leaf(script, weights, path)?,
    }
    Ok(())
}

fn declared(script: &Script, name: &str, sort: Sort) -> bool {
    script
        .declarations()
        .iter()
        .any(|declaration| declaration.name == name && declaration.sort == sort)
}

fn check_leaf(script: &Script, weights: &[(usize, i128)], path: &Path) -> Result<(), ()> {
    let rows = active_rows(script, path)?;
    let mut sum = Row::default();
    let mut references = BTreeSet::new();
    for (reference, weight) in weights {
        if *weight < 0 || !references.insert(*reference) {
            return Err(());
        }
        let row = rows.get(*reference).ok_or(())?;
        sum = Row::scaled_added(&sum, 1, row, *weight)?;
    }
    if sum.coefficients.is_empty() && sum.constant > 0 {
        Ok(())
    } else {
        eprintln!(
            "checker path: {path:?}; rows: {rows:?}; weighted sum: {sum:?}; weights: {weights:?}"
        );
        Err(())
    }
}

fn active_rows(script: &Script, path: &Path) -> Result<Vec<Row>, ()> {
    let atoms = all_rows(script)?;
    let mut result = Vec::new();
    for (index, row) in atoms.iter().enumerate() {
        if let Some(value) = path.comparisons.get(&index) {
            result.push(if *value {
                row.clone()
            } else {
                negate_row(row)?
            });
        }
    }
    for (name, bound, low) in &path.integers {
        result.push(integer_row(name, *bound, *low)?);
    }
    for assertion in script.assertions() {
        if formula_value(assertion, &atoms, path)? == Some(false) {
            result.push(constant_row(1));
            break;
        }
    }
    Ok(result)
}

fn check_unsat(script: &Script, certificate: &str) -> Result<(), ()> {
    let tree = parse_tree(certificate)?;
    check_node(script, &tree, &mut Path::default())
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum TestValue {
    Int(i128),
    Bool(bool),
}

fn check_model(script: &Script, certificate: &str) -> Result<(), ()> {
    let mut roots = parse(certificate)?.into_iter();
    let root = roots.next().ok_or(())?;
    if roots.next().is_some() {
        return Err(());
    }
    let entries = fields(&root)?;
    if atom(entries.first().ok_or(())?)? != "model"
        || entries.len().checked_sub(1).ok_or(())? != script.declarations().len()
    {
        return Err(());
    }
    let mut values = BTreeMap::new();
    for (declaration, entry) in script.declarations().iter().zip(entries.iter().skip(1)) {
        let pair = exactly(fields(entry)?, 2)?;
        if atom(pair.first().ok_or(())?)? != declaration.name {
            return Err(());
        }
        let value = match declaration.sort {
            Sort::Int => TestValue::Int(parse_integer(pair.get(1).ok_or(())?)?),
            Sort::Bool => match atom(pair.get(1).ok_or(())?)? {
                "true" => TestValue::Bool(true),
                "false" => TestValue::Bool(false),
                _ => return Err(()),
            },
        };
        if values.insert(declaration.name.clone(), value).is_some() {
            return Err(());
        }
    }
    for assertion in script.assertions() {
        if !eval_formula(assertion, &values)? {
            return Err(());
        }
    }
    Ok(())
}

fn eval_formula(formula: &Formula, values: &BTreeMap<String, TestValue>) -> Result<bool, ()> {
    match formula {
        Formula::True => Ok(true),
        Formula::False => Ok(false),
        Formula::Name(name) => match values.get(name) {
            Some(TestValue::Bool(value)) => Ok(*value),
            _ => Err(()),
        },
        Formula::Not(inner) => Ok(!eval_formula(inner, values)?),
        Formula::And(items) => {
            for item in items {
                if !eval_formula(item, values)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        Formula::Or(items) => {
            for item in items {
                if eval_formula(item, values)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        Formula::Implies(left, right) => {
            Ok(!eval_formula(left, values)? || eval_formula(right, values)?)
        }
        Formula::Le(left, right) => Ok(eval_term(left, values)? <= eval_term(right, values)?),
        Formula::Lt(left, right) => Ok(eval_term(left, values)? < eval_term(right, values)?),
        Formula::Ge(left, right) => Ok(eval_term(left, values)? >= eval_term(right, values)?),
        Formula::Gt(left, right) => Ok(eval_term(left, values)? > eval_term(right, values)?),
        Formula::Eq(left, right) => Ok(eval_term(left, values)? == eval_term(right, values)?),
    }
}

fn eval_term(term: &Term, values: &BTreeMap<String, TestValue>) -> Result<i128, ()> {
    let integers: BTreeMap<String, i128> = values
        .iter()
        .filter_map(|(name, value)| match value {
            TestValue::Int(value) => Some((name.clone(), *value)),
            TestValue::Bool(_) => None,
        })
        .collect();
    term_row(term)?.evaluate(&integers)
}

fn bounded_script(name: &str, extra: Formula) -> Script {
    let mut script = Script::new();
    must(script.declare(name, Sort::Int));
    must(script.assert(Formula::Ge(Term::name(name), Term::Neg(4))));
    must(script.assert(Formula::Le(Term::name(name), Term::Natural(4))));
    must(script.assert(extra));
    script
}

fn brute_force(script: &Script, bound: i128) -> bool {
    let radius = bound.unsigned_abs();
    let width = radius
        .checked_mul(2)
        .and_then(|value| value.checked_add(1))
        .unwrap_or(0);
    let width = usize::try_from(width).unwrap_or(0);
    let integers: Vec<&str> = script
        .declarations()
        .iter()
        .filter(|declaration| declaration.sort == Sort::Int)
        .map(|declaration| declaration.name.as_str())
        .collect();
    let booleans: Vec<&str> = script
        .declarations()
        .iter()
        .filter(|declaration| declaration.sort == Sort::Bool)
        .map(|declaration| declaration.name.as_str())
        .collect();
    let integer_count = width
        .checked_pow(integers.len().try_into().unwrap_or(u32::MAX))
        .unwrap_or(0);
    let boolean_count = 2_usize
        .checked_pow(booleans.len().try_into().unwrap_or(u32::MAX))
        .unwrap_or(0);
    for integer_bits in 0..integer_count {
        for boolean_bits in 0..boolean_count {
            let mut values = BTreeMap::new();
            let mut encoded = integer_bits;
            for name in &integers {
                let Some(digit) = encoded.checked_rem(width) else {
                    return false;
                };
                let Some(next) = encoded.checked_div(width) else {
                    return false;
                };
                let digit = i128::try_from(digit).unwrap_or(0);
                encoded = next;
                values.insert(
                    (*name).to_owned(),
                    TestValue::Int(digit.checked_sub(bound).unwrap_or(0)),
                );
            }
            for (index, name) in booleans.iter().enumerate() {
                let mask = 1_usize
                    .checked_shl(index.try_into().unwrap_or(u32::MAX))
                    .unwrap_or(0);
                values.insert(
                    (*name).to_owned(),
                    TestValue::Bool(boolean_bits & mask != 0),
                );
            }
            let satisfied = script
                .assertions()
                .iter()
                .all(|assertion| eval_formula(assertion, &values).unwrap_or(false));
            if satisfied {
                return true;
            }
        }
    }
    false
}

fn integer_term(value: i128) -> Term {
    let magnitude = value.unsigned_abs();
    let magnitude = magnitude.try_into().unwrap_or(0);
    if value < 0 {
        Term::Neg(magnitude)
    } else {
        Term::Natural(magnitude)
    }
}

#[test]
fn independent_checker_rejects_tampering() {
    let script = bounded_script(
        "x",
        Formula::And(vec![
            Formula::Ge(Term::name("x"), Term::Natural(0)),
            Formula::Lt(Term::name("x"), Term::Natural(0)),
        ]),
    );
    let certificate = must(super::unsat_tree(&script));
    must(check_unsat(&script, &certificate));
    assert!(check_unsat(&script, "(tree (leaf (0 1)))").is_err());
    assert!(check_unsat(&script, &certificate.replace("(0 1)", "(0 -1)")).is_err());
    assert!(check_unsat(&script, &certificate.replace("(leaf", "(leaf (999 1)")).is_err());
}

#[test]
fn checks_boolean_equality_and_integer_split_paths() {
    let mut script = bounded_script("x", Formula::Eq(Term::name("x"), Term::Natural(1)));
    must(script.declare("b", Sort::Bool));
    must(script.assert(Formula::name("b")));
    must(script.assert(Formula::negate(Formula::name("b"))));
    let certificate = must(super::unsat_tree(&script));
    eprintln!("boolean certificate: {certificate}");
    must(check_unsat(&script, &certificate));
    eprintln!("boolean certificate checked");

    let script = bounded_script(
        "x",
        Formula::Eq(Term::mul(2, Term::name("x")), Term::Natural(1)),
    );
    let certificate = must(super::unsat_tree(&script));
    assert!(certificate.contains("(int x 0"));
    eprintln!("integer certificate: {certificate}");
    must(check_unsat(&script, &certificate));
}

#[test]
fn rejects_sat_tree_and_unbounded_search() {
    let script = bounded_script("x", Formula::Ge(Term::name("x"), Term::Natural(0)));
    assert_eq!(super::unsat_tree(&script), Err(CertError::NotUnsat));
    let mut unbounded = Script::new();
    must(unbounded.declare("x", Sort::Int));
    must(unbounded.assert(Formula::Ge(Term::name("x"), Term::Natural(0))));
    assert_eq!(super::unsat_tree(&unbounded), Err(CertError::Unbounded));
}

#[test]
fn model_certificates_are_independently_checked() {
    let solver = must(solver::find());
    let mut script = bounded_script("x", Formula::Gt(Term::name("x"), Term::Natural(0)));
    must(script.declare("b", Sort::Bool));
    must(script.assert(Formula::name("b")));
    let verdict = must(solver.ask(&must(script.text()), WATCHDOG));
    assert_eq!(verdict.answer, Answer::Sat);
    let certificate = must(super::sat_model(&solver, &script, WATCHDOG));
    must(check_model(&script, &certificate));
    assert!(check_model(&script, &certificate.replace("(b true)", "(b false)")).is_err());
    assert!(check_model(&script, "(model (x 0) (b true))").is_err());
}

#[test]
fn generated_agreement_with_z3_tree_and_brute_force() {
    let solver = must(solver::find());
    let mut checked = 0_usize;
    for x_bound in -3_i128..=3 {
        for y_bound in -2_i128..=2 {
            for operator in 0_u8..6 {
                for modulus in 2_i128..=4 {
                    let mut script = Script::new();
                    must(script.declare("x", Sort::Int));
                    must(script.declare("y", Sort::Int));
                    for name in ["x", "y"] {
                        must(script.assert(Formula::Ge(Term::name(name), Term::Neg(3))));
                        must(script.assert(Formula::Le(Term::name(name), Term::Natural(3))));
                    }
                    let x = Term::name("x");
                    let y = Term::name("y");
                    let lhs = Term::add(vec![Term::mul(2, x.clone()), Term::mul(3, y.clone())]);
                    let rhs = integer_term(x_bound);
                    let comparison = match operator {
                        0 => Formula::Le(lhs, rhs),
                        1 => Formula::Lt(lhs, rhs),
                        2 => Formula::Ge(lhs, rhs),
                        3 => Formula::Gt(lhs, rhs),
                        4 => Formula::Eq(lhs, rhs),
                        _ => Formula::Eq(
                            Term::mul(modulus.unsigned_abs().try_into().unwrap_or(2), x),
                            integer_term(y_bound),
                        ),
                    };
                    must(script.assert(comparison));
                    let expected_sat = brute_force(&script, 3);
                    let verdict = must(solver.ask(&must(script.text()), WATCHDOG));
                    assert_eq!(verdict.answer == Answer::Sat, expected_sat);
                    if expected_sat {
                        let model = must(super::sat_model(&solver, &script, WATCHDOG));
                        must(check_model(&script, &model));
                        assert_eq!(super::unsat_tree(&script), Err(CertError::NotUnsat));
                    } else {
                        let tree = must(super::unsat_tree(&script));
                        if check_unsat(&script, &tree).is_err() {
                            eprintln!("rejected script:\n{}", must(script.text()));
                            eprintln!("rejected tree: {tree}");
                        }
                        must(check_unsat(&script, &tree));
                        assert_eq!(tree, must(super::unsat_tree(&script)));
                    }
                    checked = checked.checked_add(1).unwrap_or(0);
                }
            }
        }
    }
    assert!(checked >= 400);
}

fn division_sat(divisor: i128, quotient: i128, remainder: i128, mode: u8) -> bool {
    for actual_quotient in -12_i128..=12 {
        let Some(product) = actual_quotient.checked_mul(divisor) else {
            continue;
        };
        let Some(dividend) = product.checked_add(remainder) else {
            continue;
        };
        if !(-12..=12).contains(&dividend) {
            continue;
        }
        let expected = match mode {
            0 => actual_quotient == quotient,
            1 => actual_quotient <= quotient,
            _ => actual_quotient >= quotient,
        };
        if expected {
            return true;
        }
    }
    false
}

#[test]
fn generated_division_shape_agreement() {
    let solver = must(solver::find());
    let mut checked = 0_usize;
    for divisor in 1_i128..=4 {
        for quotient in -2_i128..=2 {
            for remainder in 0_i128..divisor {
                for mode in 0_u8..3 {
                    let mut script = Script::new();
                    must(script.declare("n", Sort::Int));
                    must(script.declare("q", Sort::Int));
                    for name in ["n", "q"] {
                        must(script.assert(Formula::Ge(Term::name(name), Term::Neg(12))));
                        must(script.assert(Formula::Le(Term::name(name), Term::Natural(12))));
                    }
                    let product = Term::mul(
                        divisor.unsigned_abs().try_into().unwrap_or(1),
                        Term::name("q"),
                    );
                    let reconstructed = Term::add(vec![
                        product,
                        Term::Natural(remainder.unsigned_abs().try_into().unwrap_or(0)),
                    ]);
                    must(script.assert(Formula::Eq(Term::name("n"), reconstructed)));
                    let expected = match mode {
                        0 => Formula::Eq(Term::name("q"), integer_term(quotient)),
                        1 => Formula::Le(Term::name("q"), integer_term(quotient)),
                        _ => Formula::Ge(Term::name("q"), integer_term(quotient)),
                    };
                    must(script.assert(expected));
                    let expected_sat = division_sat(divisor, quotient, remainder, mode);
                    let verdict = must(solver.ask(&must(script.text()), WATCHDOG));
                    assert_eq!(verdict.answer == Answer::Sat, expected_sat);
                    if expected_sat {
                        must(check_model(
                            &script,
                            &must(super::sat_model(&solver, &script, WATCHDOG)),
                        ));
                    } else {
                        must(check_unsat(&script, &must(super::unsat_tree(&script))));
                    }
                    checked = checked.checked_add(1).unwrap_or(0);
                }
            }
        }
    }
    assert!(checked >= 200);
}
