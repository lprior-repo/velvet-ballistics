//! Comparisons and Boolean narrowing for one binary64 interval.

use super::Interval;

/// An ordering relation between a float and a constant.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FloatRelation {
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Equal,
    NotEqual,
}

/// A Boolean guard over one float and constants.
///
/// `Not`, `And`, and `Or` compose guards. An unknown comparison leaves the
/// interval unchanged; an empty narrowed interval denotes a dead route.
#[derive(Clone, Debug, PartialEq)]
pub enum FloatGuard {
    Compare(FloatRelation, f64),
    Not(Box<FloatGuard>),
    And(Box<FloatGuard>, Box<FloatGuard>),
    Or(Box<FloatGuard>, Box<FloatGuard>),
}

impl std::ops::Not for FloatGuard {
    type Output = Self;

    fn not(self) -> Self::Output {
        self.negated()
    }
}

impl FloatGuard {
    pub fn compare(relation: FloatRelation, constant: f64) -> Result<Self, String> {
        if constant.is_finite() {
            Ok(Self::Compare(relation, constant))
        } else {
            Err("float comparison constant must be finite".into())
        }
    }

    pub fn negated(self) -> Self {
        Self::Not(Box::new(self))
    }

    pub fn and(self, rhs: Self) -> Self {
        Self::And(Box::new(self), Box::new(rhs))
    }

    pub fn or(self, rhs: Self) -> Self {
        Self::Or(Box::new(self), Box::new(rhs))
    }

    /// The proved value of this guard on `values`, if all outcomes agree.
    pub fn evaluate(&self, values: Interval) -> Option<bool> {
        match self {
            Self::Compare(relation, constant) => values.compare_constant(*relation, *constant),
            Self::Not(guard) => guard.evaluate(values).map(|value| !value),
            Self::And(left, right) => match (left.evaluate(values), right.evaluate(values)) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            },
            Self::Or(left, right) => match (left.evaluate(values), right.evaluate(values)) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            },
        }
    }

    /// Narrows `values` to an over-approximation of the values satisfying this guard.
    pub fn narrow(&self, values: Interval) -> Interval {
        match self {
            Self::Compare(relation, constant) => values.narrow_constant(*relation, *constant),
            Self::Not(guard) => guard.narrow_complement(values),
            Self::And(left, right) => {
                let left = left.narrow(values);
                let right = right.narrow(values);
                left.meet(right)
            }
            Self::Or(left, right) => left.narrow(values).join(right.narrow(values)),
        }
    }

    /// Narrows to an over-approximation of the values falsifying this guard.
    pub fn narrow_complement(&self, values: Interval) -> Interval {
        match self {
            Self::Compare(relation, constant) => {
                values.narrow_complement_constant(*relation, *constant)
            }
            Self::Not(guard) => guard.narrow(values),
            Self::And(left, right) => left
                .narrow_complement(values)
                .join(right.narrow_complement(values)),
            Self::Or(left, right) => left
                .narrow_complement(values)
                .meet(right.narrow_complement(values)),
        }
    }
}

impl Interval {
    /// Compares every value in `self` with every value in `rhs`.
    ///
    /// Returns `None` when the relation is not decided by the intervals.
    pub fn compare_interval(self, rhs: Self, relation: FloatRelation) -> Option<bool> {
        let (Some((a, b)), Some((c, d))) = (self.endpoints(), rhs.endpoints()) else {
            return None;
        };
        match relation {
            FloatRelation::Less => {
                if b < c {
                    Some(true)
                } else if a >= d {
                    Some(false)
                } else {
                    None
                }
            }
            FloatRelation::LessEqual => {
                if b <= c {
                    Some(true)
                } else if a > d {
                    Some(false)
                } else {
                    None
                }
            }
            FloatRelation::Greater => {
                if a > d {
                    Some(true)
                } else if b <= c {
                    Some(false)
                } else {
                    None
                }
            }
            FloatRelation::GreaterEqual => {
                if a >= d {
                    Some(true)
                } else if b < c {
                    Some(false)
                } else {
                    None
                }
            }
            FloatRelation::Equal => {
                if b < c || a > d {
                    Some(false)
                } else if a == b && a == c && c == d {
                    Some(true)
                } else {
                    None
                }
            }
            FloatRelation::NotEqual => {
                if b < c || a > d {
                    Some(true)
                } else if a == b && a == c && c == d {
                    Some(false)
                } else {
                    None
                }
            }
        }
    }

    /// Compares this interval with a finite constant, returning `None` if undecided.
    pub fn compare_constant(self, relation: FloatRelation, constant: f64) -> Option<bool> {
        if !constant.is_finite() {
            return None;
        }
        self.compare_interval(Interval::singleton(constant)?, relation)
    }

    /// Narrows to values falsifying an ordered comparison with a constant.
    fn narrow_complement_constant(self, relation: FloatRelation, constant: f64) -> Self {
        let opposite = match relation {
            FloatRelation::Less => FloatRelation::GreaterEqual,
            FloatRelation::LessEqual => FloatRelation::Greater,
            FloatRelation::Greater => FloatRelation::LessEqual,
            FloatRelation::GreaterEqual => FloatRelation::Less,
            FloatRelation::Equal => FloatRelation::NotEqual,
            FloatRelation::NotEqual => FloatRelation::Equal,
        };
        self.narrow_constant(opposite, constant)
    }

    /// Narrows to values satisfying an ordered comparison with a constant.
    pub fn narrow_constant(self, relation: FloatRelation, constant: f64) -> Self {
        if !constant.is_finite() {
            return self;
        }
        let Some((lo, hi)) = self.endpoints() else {
            return self;
        };
        match relation {
            FloatRelation::Less => match Self::new(lo, constant.next_down()) {
                Some(narrowed) => self.meet(narrowed),
                None => Self::EMPTY,
            },
            FloatRelation::LessEqual => match Self::new(lo, constant) {
                Some(narrowed) => self.meet(narrowed),
                None => Self::EMPTY,
            },
            FloatRelation::Greater => match Self::new(constant.next_up(), hi) {
                Some(narrowed) => self.meet(narrowed),
                None => Self::EMPTY,
            },
            FloatRelation::GreaterEqual => match Self::new(constant, hi) {
                Some(narrowed) => self.meet(narrowed),
                None => Self::EMPTY,
            },
            FloatRelation::Equal => match Self::singleton(constant) {
                Some(narrowed) => self.meet(narrowed),
                None => Self::EMPTY,
            },
            // A one-point hole is not representable by one interval.
            FloatRelation::NotEqual => self,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FloatGuard, FloatRelation, Interval};

    fn interval(lo: f64, hi: f64) -> Result<Interval, String> {
        Interval::new(lo, hi).ok_or_else(|| "valid test interval".into())
    }

    #[test]
    fn comparisons_are_three_valued() -> Result<(), String> {
        let values = interval(0.0, 10.0)?;
        let cases = [
            (FloatRelation::Less, 11.0, Some(true)),
            (FloatRelation::Less, 0.0, Some(false)),
            (FloatRelation::Less, 5.0, None),
            (FloatRelation::Equal, 5.0, None),
            (FloatRelation::Equal, 11.0, Some(false)),
            (FloatRelation::NotEqual, 5.0, None),
        ];
        for (relation, constant, expected) in cases {
            if values.compare_constant(relation, constant) != expected {
                return Err(format!("comparison {relation:?} with {constant}"));
            }
        }
        Ok(())
    }

    #[test]
    fn guards_narrow_ordered_bounds_and_dead_routes() -> Result<(), String> {
        let values = interval(-10.0, 10.0)?;
        let less = FloatGuard::compare(FloatRelation::Less, 0.0)?;
        if less.narrow(values).endpoints() != interval(-10.0, -f64::from_bits(1))?.endpoints() {
            return Err("strict less-than narrowing".into());
        }
        if (!less).narrow(values).endpoints() != Some((0.0, 10.0)) {
            return Err("comparison negation narrowing".into());
        }
        let dead = FloatGuard::compare(FloatRelation::Greater, 20.0)?;
        if !dead.narrow(values).is_empty() || dead.evaluate(values) != Some(false) {
            return Err("dead route".into());
        }
        let not_equal = !FloatGuard::compare(FloatRelation::Equal, 0.0)?;
        if not_equal.narrow(values) != values {
            return Err("sound one-point hole approximation".into());
        }
        Ok(())
    }

    #[test]
    fn boolean_guards_use_intersection_and_union() -> Result<(), String> {
        let values = interval(-10.0, 10.0)?;
        let negative = FloatGuard::compare(FloatRelation::Less, 0.0)?;
        let large = FloatGuard::compare(FloatRelation::Greater, 5.0)?;
        let both = negative.clone().and(large.clone());
        if !both.narrow(values).is_empty() {
            return Err("impossible conjunction".into());
        }
        let either = negative.or(large);
        if !either.narrow(values).contains(-1.0) || !either.narrow(values).contains(6.0) {
            return Err("disjunction union".into());
        }
        if either.evaluate(interval(6.0, 6.0)?) != Some(true)
            || either.evaluate(interval(1.0, 1.0)?) != Some(false)
        {
            return Err("decided disjunction".into());
        }
        Ok(())
    }
}
