//! Exact linear forms, formula evaluation, and comparison normalization.

use crate::proof::lia::{Formula, Script, Sort, Term};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Value {
    Int(i128),
    Bool(bool),
}

/// The expression `constant + sum(coefficient * variable) <= 0`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Linear {
    pub(crate) constant: i128,
    pub(crate) coefficients: BTreeMap<String, i128>,
}

impl Linear {
    pub(crate) fn constant(value: i128) -> Self {
        Self {
            constant: value,
            coefficients: BTreeMap::new(),
        }
    }

    pub(crate) fn term(term: &Term) -> Result<Self, ()> {
        match term {
            Term::Natural(value) => Ok(Self::constant(i128::from(*value))),
            Term::Neg(value) => Ok(Self::constant(i128::from(*value).checked_neg().ok_or(())?)),
            Term::Name(name) => {
                let mut coefficients = BTreeMap::new();
                coefficients.insert(name.clone(), 1);
                Ok(Self {
                    constant: 0,
                    coefficients,
                })
            }
            Term::Add(terms) => {
                let mut result = Self::constant(0);
                for term in terms {
                    result = result.add(&Self::term(term)?)?;
                }
                Ok(result)
            }
            Term::Sub(left, right) => Self::term(left)?.sub(&Self::term(right)?),
            Term::Mul {
                negative,
                magnitude,
                term,
            } => {
                let magnitude = i128::from(*magnitude);
                let magnitude = if *negative {
                    magnitude.checked_neg().ok_or(())?
                } else {
                    magnitude
                };
                Self::term(term)?.scale(magnitude)
            }
        }
    }

    pub(crate) fn add(&self, rhs: &Self) -> Result<Self, ()> {
        self.add_checked(rhs)
    }

    pub(crate) fn sub(&self, rhs: &Self) -> Result<Self, ()> {
        self.add_checked(&rhs.neg()?)
    }

    pub(crate) fn add_checked(&self, rhs: &Self) -> Result<Self, ()> {
        let mut result = self.clone();
        result.constant = result.constant.checked_add(rhs.constant).ok_or(())?;
        for (name, coefficient) in &rhs.coefficients {
            let old = result.coefficients.get(name).copied().unwrap_or(0);
            let value = old.checked_add(*coefficient).ok_or(())?;
            result.coefficients.insert(name.clone(), value);
        }
        result.remove_zeros();
        Ok(result)
    }

    pub(crate) fn neg(&self) -> Result<Self, ()> {
        self.scale(-1)
    }

    pub(crate) fn scale(&self, factor: i128) -> Result<Self, ()> {
        let mut result = Self::constant(self.constant.checked_mul(factor).ok_or(())?);
        for (name, coefficient) in &self.coefficients {
            result
                .coefficients
                .insert(name.clone(), coefficient.checked_mul(factor).ok_or(())?);
        }
        result.remove_zeros();
        Ok(result)
    }

    pub(crate) fn negated(&self) -> Result<Self, ()> {
        self.neg()?.add_checked(&Self::constant(1))
    }

    pub(crate) fn coefficient(&self, name: &str) -> i128 {
        self.coefficients.get(name).copied().unwrap_or(0)
    }

    pub(crate) fn evaluate(&self, values: &BTreeMap<String, i128>) -> Result<i128, ()> {
        let mut result = self.constant;
        for (name, coefficient) in &self.coefficients {
            let value = values.get(name).ok_or(())?;
            result = result
                .checked_add(coefficient.checked_mul(*value).ok_or(())?)
                .ok_or(())?;
        }
        Ok(result)
    }

    fn remove_zeros(&mut self) {
        self.coefficients.retain(|_, coefficient| *coefficient != 0);
    }
}

pub(crate) fn atoms(formula: &Formula, output: &mut Vec<Linear>) -> Result<(), ()> {
    match formula {
        Formula::True | Formula::False | Formula::Name(_) => Ok(()),
        Formula::Not(inner) => atoms(inner, output),
        Formula::And(items) | Formula::Or(items) => {
            for item in items {
                atoms(item, output)?;
            }
            Ok(())
        }
        Formula::Implies(left, right) => {
            atoms(left, output)?;
            atoms(right, output)
        }
        Formula::Le(left, right) => push_atom(difference(left, right)?, output),
        Formula::Lt(left, right) => push_atom(
            difference(left, right)?.add_checked(&Linear::constant(1))?,
            output,
        ),
        Formula::Ge(left, right) => push_atom(difference(right, left)?, output),
        Formula::Gt(left, right) => push_atom(
            difference(right, left)?.add_checked(&Linear::constant(1))?,
            output,
        ),
        Formula::Eq(left, right) => {
            push_atom(difference(left, right)?, output)?;
            push_atom(difference(right, left)?, output)
        }
    }
}

fn difference(left: &Term, right: &Term) -> Result<Linear, ()> {
    Linear::term(left)?.sub(&Linear::term(right)?)
}

fn push_atom(atom: Linear, output: &mut Vec<Linear>) -> Result<(), ()> {
    if !output.contains(&atom) {
        output.push(atom);
    }
    Ok(())
}

pub(crate) fn script_atoms(script: &Script) -> Result<Vec<Linear>, ()> {
    let mut result = Vec::new();
    for assertion in script.assertions() {
        atoms(assertion, &mut result)?;
    }
    Ok(result)
}

pub(crate) fn simplify(
    formula: &Formula,
    booleans: &BTreeMap<String, bool>,
    comparisons: &BTreeMap<Linear, bool>,
) -> Result<Formula, ()> {
    match formula {
        Formula::True | Formula::False => Ok(formula.clone()),
        Formula::Name(name) => Ok(booleans.get(name).map_or_else(
            || formula.clone(),
            |value| {
                if *value {
                    Formula::True
                } else {
                    Formula::False
                }
            },
        )),
        Formula::Not(inner) => match simplify(inner, booleans, comparisons)? {
            Formula::True => Ok(Formula::False),
            Formula::False => Ok(Formula::True),
            inner => Ok(Formula::Not(Box::new(inner))),
        },
        Formula::And(items) => simplify_many(items, booleans, comparisons, true),
        Formula::Or(items) => simplify_many(items, booleans, comparisons, false),
        Formula::Implies(left, right) => {
            let left = simplify(left, booleans, comparisons)?;
            let right = simplify(right, booleans, comparisons)?;
            match (left, right) {
                (Formula::False, _) | (_, Formula::True) => Ok(Formula::True),
                (Formula::True, right) => Ok(right),
                (left, Formula::False) => Ok(Formula::Not(Box::new(left))),
                (left, right) => Ok(Formula::Implies(Box::new(left), Box::new(right))),
            }
        }
        Formula::Le(left, right) => comparison(difference(left, right)?, comparisons, formula),
        Formula::Lt(left, right) => comparison(
            difference(left, right)?.add_checked(&Linear::constant(1))?,
            comparisons,
            formula,
        ),
        Formula::Ge(left, right) => comparison(difference(right, left)?, comparisons, formula),
        Formula::Gt(left, right) => comparison(
            difference(right, left)?.add_checked(&Linear::constant(1))?,
            comparisons,
            formula,
        ),
        Formula::Eq(left, right) => {
            let forward = difference(left, right)?;
            let backward = difference(right, left)?;
            match (comparisons.get(&forward), comparisons.get(&backward)) {
                (Some(false), _) | (_, Some(false)) => Ok(Formula::False),
                (Some(true), Some(true)) => Ok(Formula::True),
                _ => Ok(formula.clone()),
            }
        }
    }
}

fn comparison(
    atom: Linear,
    comparisons: &BTreeMap<Linear, bool>,
    original: &Formula,
) -> Result<Formula, ()> {
    Ok(comparisons.get(&atom).map_or_else(
        || Ok(original.clone()),
        |value| {
            Ok(if *value {
                Formula::True
            } else {
                Formula::False
            })
        },
    ))?
}

fn simplify_many(
    items: &[Formula],
    booleans: &BTreeMap<String, bool>,
    comparisons: &BTreeMap<Linear, bool>,
    conjunction: bool,
) -> Result<Formula, ()> {
    let mut simplified = Vec::new();
    for item in items {
        let item = simplify(item, booleans, comparisons)?;
        match item {
            Formula::True if conjunction => {}
            Formula::False if !conjunction => {}
            Formula::True => return Ok(Formula::True),
            Formula::False => return Ok(Formula::False),
            item => simplified.push(item),
        }
    }
    if simplified.is_empty() {
        return Ok(if conjunction {
            Formula::True
        } else {
            Formula::False
        });
    }
    if simplified.len() == 1 {
        return simplified.pop().ok_or(());
    }
    Ok(if conjunction {
        Formula::And(simplified)
    } else {
        Formula::Or(simplified)
    })
}

pub(crate) fn complete_eval(
    formula: &Formula,
    values: &BTreeMap<String, Value>,
) -> Result<bool, ()> {
    match formula {
        Formula::True => Ok(true),
        Formula::False => Ok(false),
        Formula::Name(name) => match values.get(name) {
            Some(Value::Bool(value)) => Ok(*value),
            _ => Err(()),
        },
        Formula::Not(inner) => Ok(!complete_eval(inner, values)?),
        Formula::And(items) => {
            for item in items {
                if !complete_eval(item, values)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        Formula::Or(items) => {
            for item in items {
                if complete_eval(item, values)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        Formula::Implies(left, right) => {
            Ok(!complete_eval(left, values)? || complete_eval(right, values)?)
        }
        Formula::Le(left, right) => Ok(term_value(left, values)? <= term_value(right, values)?),
        Formula::Lt(left, right) => Ok(term_value(left, values)? < term_value(right, values)?),
        Formula::Ge(left, right) => Ok(term_value(left, values)? >= term_value(right, values)?),
        Formula::Gt(left, right) => Ok(term_value(left, values)? > term_value(right, values)?),
        Formula::Eq(left, right) => Ok(term_value(left, values)? == term_value(right, values)?),
    }
}

pub(crate) fn term_value(term: &Term, values: &BTreeMap<String, Value>) -> Result<i128, ()> {
    let mut integers = BTreeMap::new();
    for (name, value) in values {
        if let Value::Int(value) = value {
            integers.insert(name.clone(), *value);
        }
    }
    Linear::term(term)?.evaluate(&integers)
}

pub(crate) fn check_sorts(script: &Script) -> Result<(), ()> {
    let declarations: BTreeMap<&str, Sort> = script
        .declarations()
        .iter()
        .map(|declaration| (declaration.name.as_str(), declaration.sort))
        .collect();
    for assertion in script.assertions() {
        check_formula(assertion, &declarations)?;
    }
    Ok(())
}

fn check_formula(formula: &Formula, declarations: &BTreeMap<&str, Sort>) -> Result<(), ()> {
    match formula {
        Formula::True | Formula::False => Ok(()),
        Formula::Name(name) if declarations.get(name.as_str()) == Some(&Sort::Bool) => Ok(()),
        Formula::Name(_) => Err(()),
        Formula::Not(inner) => check_formula(inner, declarations),
        Formula::And(items) | Formula::Or(items) => {
            for item in items {
                check_formula(item, declarations)?;
            }
            Ok(())
        }
        Formula::Implies(left, right) => {
            check_formula(left, declarations)?;
            check_formula(right, declarations)
        }
        Formula::Le(left, right)
        | Formula::Lt(left, right)
        | Formula::Ge(left, right)
        | Formula::Gt(left, right)
        | Formula::Eq(left, right) => {
            check_term(left, declarations)?;
            check_term(right, declarations)
        }
    }
}

fn check_term(term: &Term, declarations: &BTreeMap<&str, Sort>) -> Result<(), ()> {
    match term {
        Term::Natural(_) | Term::Neg(_) => Ok(()),
        Term::Name(name) if declarations.get(name.as_str()) == Some(&Sort::Int) => Ok(()),
        Term::Name(_) => Err(()),
        Term::Add(items) => {
            for item in items {
                check_term(item, declarations)?;
            }
            Ok(())
        }
        Term::Sub(left, right) => {
            check_term(left, declarations)?;
            check_term(right, declarations)
        }
        Term::Mul { term, .. } => check_term(term, declarations),
    }
}
