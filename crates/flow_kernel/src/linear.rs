use std::collections::BTreeMap;

use crate::reader::SExpr;
use crate::Refusal;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Sort {
    Int,
    Bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Linear {
    pub(crate) constant: i128,
    pub(crate) terms: BTreeMap<usize, i128>,
}

impl Linear {
    pub(crate) fn constant(value: i128) -> Self {
        Self {
            constant: value,
            terms: BTreeMap::new(),
        }
    }

    pub(crate) fn variable(index: usize) -> Self {
        let mut terms = BTreeMap::new();
        terms.insert(index, 1);
        Self {
            constant: 0,
            terms,
        }
    }

    pub(crate) fn add(&self, other: &Self) -> Result<Self, Refusal> {
        let mut result = self.clone();
        result.constant = result.constant.checked_add(other.constant).ok_or(Refusal::Overflow)?;
        for (&index, &coefficient) in &other.terms {
            let old = result.terms.get(&index).copied().unwrap_or(0);
            let new = old.checked_add(coefficient).ok_or(Refusal::Overflow)?;
            if new == 0 {
                result.terms.remove(&index);
            } else {
                result.terms.insert(index, new);
            }
        }
        Ok(result)
    }

    pub(crate) fn neg(&self) -> Result<Self, Refusal> {
        self.scale(-1)
    }

    pub(crate) fn sub(&self, other: &Self) -> Result<Self, Refusal> {
        self.add(&other.neg()?)
    }

    pub(crate) fn scale(&self, factor: i128) -> Result<Self, Refusal> {
        let mut result = Self {
            constant: self.constant.checked_mul(factor).ok_or(Refusal::Overflow)?,
            terms: BTreeMap::new(),
        };
        for (&index, &coefficient) in &self.terms {
            let new = coefficient.checked_mul(factor).ok_or(Refusal::Overflow)?;
            if new != 0 {
                result.terms.insert(index, new);
            }
        }
        Ok(result)
    }

    pub(crate) fn evaluate(&self, values: &[i128]) -> Result<i128, Refusal> {
        let mut total = self.constant;
        for (&index, &coefficient) in &self.terms {
            let value = values.get(index).ok_or(Refusal::Undeclared)?;
            let product = coefficient.checked_mul(*value).ok_or(Refusal::Overflow)?;
            total = total.checked_add(product).ok_or(Refusal::Overflow)?;
        }
        Ok(total)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Formula {
    Constant(bool),
    Variable(usize),
    Not(Box<Formula>),
    And(Vec<Formula>),
    Or(Vec<Formula>),
    Le(Linear),
}

impl Formula {
    pub(crate) fn evaluate(&self, bools: &[bool], ints: &[i128]) -> Result<bool, Refusal> {
        match self {
            Self::Constant(value) => Ok(*value),
            Self::Variable(index) => bools.get(*index).copied().ok_or(Refusal::Undeclared),
            Self::Not(inner) => Ok(!inner.evaluate(bools, ints)?),
            Self::And(items) => {
                for item in items {
                    if !item.evaluate(bools, ints)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Self::Or(items) => {
                for item in items {
                    if item.evaluate(bools, ints)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            Self::Le(linear) => Ok(linear.evaluate(ints)? <= 0),
        }
    }
}

pub(crate) fn natural(text: &str) -> Result<i128, Refusal> {
    if text.is_empty()
        || (text.len() > 1 && text.starts_with('0'))
        || !text.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(Refusal::Syntax);
    }
    text.parse::<i128>().map_err(|_| Refusal::Overflow)
}

pub(crate) fn integer(value: &SExpr) -> Result<i128, Refusal> {
    if let Ok(text) = value.atom() {
        return natural(text);
    }
    let items = value.list()?;
    if items.len() != 2 || !items.first().is_some_and(|item| item.is_atom("-")) {
        return Err(Refusal::Syntax);
    }
    let magnitude = natural(items.get(1).ok_or(Refusal::Syntax)?.atom()?)?;
    magnitude.checked_neg().ok_or(Refusal::Overflow)
}

pub(crate) fn name(text: &str) -> Result<(), Refusal> {
    let mut bytes = text.bytes();
    let Some(first) = bytes.next() else {
        return Err(Refusal::Syntax);
    };
    if !(first.is_ascii_alphabetic() || first == b'_')
        || !bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return Err(Refusal::Syntax);
    }
    Ok(())
}
