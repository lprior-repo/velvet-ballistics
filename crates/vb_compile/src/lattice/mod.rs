//! Finite, closed constraint domain for Velvet. No imports, references or runtime evaluation.
#![forbid(unsafe_code, unused_must_use, unconditional_recursion)]
#![deny(clippy::pedantic)]
mod parse;
mod policy;
mod record;
#[cfg(test)]
mod tests;

pub use parse::parse_constraint;
pub use policy::{check_child_map, check_http, check_map, check_positive};
pub use record::{Field, Violation, check_record};

const MAX_FIELDS: usize = 64;
const MAX_TEXT: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value<'a> {
    Int(i64),
    Bool(bool),
    Text(&'a str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Interval(i64, i64);

impl Interval {
    fn meet(self, other: Self) -> Option<Self> {
        let shared = Self(self.0.max(other.0), self.1.min(other.1));
        (shared.0 <= shared.1).then_some(shared)
    }
    fn includes(self, n: i64) -> bool {
        (self.0..=self.1).contains(&n)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Domain {
    Bottom,
    Top,
    Int(Interval),
    Length(Interval),
    Bool,
    Labels(Vec<String>),
}

/// Immutable normal form. Only checked constructors can produce a finite union.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct Constraint(Domain);

impl Constraint {
    pub(crate) fn bounds(&self) -> Option<(i64, i64)> {
        if let Domain::Int(i) = self.0 {
            Some((i.0, i.1))
        } else {
            None
        }
    }

    pub const TOP: Self = Self(Domain::Top);
    pub const BOTTOM: Self = Self(Domain::Bottom);
    pub const BOOL: Self = Self(Domain::Bool);

    pub fn integer(min: i64, max: i64) -> Self {
        if min > max {
            Self::BOTTOM
        } else {
            Self(Domain::Int(Interval(min, max)))
        }
    }

    pub fn text(min: i64, max: i64) -> Self {
        Self::interval(
            Interval(0, i64::from(u32::MAX)).meet(Interval(min, max)),
            true,
        )
    }

    fn interval(bounds: Option<Interval>, length: bool) -> Self {
        match bounds {
            None => Self::BOTTOM,
            Some(v) if length => Self(Domain::Length(v)),
            Some(v) => Self(Domain::Int(v)),
        }
    }

    /// Construct a set of exact strings in byte order.
    ///
    /// # Errors
    /// Rejects oversized sets or elements rather than truncating.
    pub fn labels(values: &[&str]) -> Result<Self, &'static str> {
        if values.len() > MAX_FIELDS || values.iter().any(|s| s.len() > MAX_TEXT) {
            return Err("E_BUDGET");
        }
        let mut sorted: Vec<String> = values.iter().map(|s| (*s).to_owned()).collect();
        sorted.sort_unstable();
        sorted.dedup();
        Ok(Self::set(sorted))
    }

    fn set(members: Vec<String>) -> Self {
        if members.is_empty() {
            Self::BOTTOM
        } else {
            Self(Domain::Labels(members))
        }
    }

    #[must_use]
    pub fn admits(&self, value: Value<'_>) -> bool {
        match (&self.0, value) {
            (Domain::Top, _) | (Domain::Bool, Value::Bool(_)) => true,
            (Domain::Int(bounds), Value::Int(n)) => bounds.includes(n),
            (Domain::Length(bounds), Value::Text(s)) => {
                i64::try_from(s.len()).is_ok_and(|n| bounds.includes(n))
            }
            (Domain::Labels(names), Value::Text(s)) => {
                names.binary_search_by(|name| name.as_str().cmp(s)).is_ok()
            }
            _ => false,
        }
    }

    fn restrict(&self, names: &[String]) -> Self {
        Self::set(
            names
                .iter()
                .filter(|s| self.admits(Value::Text(s)))
                .cloned()
                .collect(),
        )
    }

    pub fn meet(&self, rhs: &Self) -> Self {
        use Domain::{Bool, Int, Labels, Length, Top};
        match (&self.0, &rhs.0) {
            (Top, _) => rhs.clone(),
            (_, Top) => self.clone(),
            (Bool, Bool) => Self::BOOL,
            (Int(a), Int(b)) => Self::interval(a.meet(*b), false),
            (Length(a), Length(b)) => Self::interval(a.meet(*b), true),
            (Labels(names), _) => rhs.restrict(names),
            (_, Labels(names)) => self.restrict(names),
            _ => Self::BOTTOM,
        }
    }

    /// A nonempty intersection alone is insufficient to authorize a declaration.
    ///
    /// # Errors
    /// Refuses disjoint domains and any request extending beyond the grant.
    pub fn narrow(&self, requested: &Self) -> Result<Self, &'static str> {
        let result = self.meet(requested);
        if result == Self::BOTTOM {
            return Err("E_BOTTOM");
        }
        if result != *requested {
            return Err("E_WIDEN");
        }
        Ok(result)
    }
}
