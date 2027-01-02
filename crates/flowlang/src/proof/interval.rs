//! Outward-rounded intervals over the finite binary64 values used by Flow.

use core::cmp::Ordering;

mod arithmetic;
mod builtins;
mod narrowing;
mod totals;
pub use arithmetic::ArithmeticError;
pub use builtins::BuiltinError;
pub use narrowing::{FloatGuard, FloatRelation};
pub use totals::{MAX_TOTAL_COUNT, TotalError};

/// A nonempty or empty interval of finite binary64 endpoints.
///
/// Flow stores negative zero as zero, so both zero signs denote the same value.
#[derive(Clone, Copy, Debug)]
pub struct Interval {
    bounds: Option<(f64, f64)>,
}

impl Interval {
    /// The interval containing no values.
    pub const EMPTY: Self = Self { bounds: None };

    /// The interval containing every finite binary64 value.
    pub const FULL: Self = Self::new_unchecked(f64::MIN, f64::MAX);

    /// Makes an interval, or returns `None` when `lo > hi` or an endpoint is not finite.
    pub const fn new(lo: f64, hi: f64) -> Option<Self> {
        if !lo.is_finite() || !hi.is_finite() || lo > hi {
            return None;
        }
        Some(Self::new_unchecked(
            if lo == 0.0 { 0.0 } else { lo },
            if hi == 0.0 { 0.0 } else { hi },
        ))
    }

    const fn new_unchecked(lo: f64, hi: f64) -> Self {
        Self {
            bounds: Some((lo, hi)),
        }
    }

    /// The one-value interval at `value`.
    pub const fn singleton(value: f64) -> Option<Self> {
        Self::new(value, value)
    }

    /// Returns whether this interval has no values.
    pub const fn is_empty(self) -> bool {
        self.bounds.is_none()
    }

    /// Returns the inclusive endpoints, or `None` for the empty interval.
    pub const fn endpoints(self) -> Option<(f64, f64)> {
        self.bounds
    }

    /// Returns whether `value` is in this interval.
    pub fn contains(self, value: f64) -> bool {
        if value == 0.0 {
            return match self.bounds {
                Some((lo, hi)) => lo <= 0.0 && 0.0 <= hi,
                None => false,
            };
        }
        value.is_finite()
            && match self.bounds {
                Some((lo, hi)) => lo <= value && value <= hi,
                None => false,
            }
    }

    /// The least interval containing both operands.
    pub fn join(self, other: Self) -> Self {
        match (self.bounds, other.bounds) {
            (None, _) => other,
            (_, None) => self,
            (Some((a, b)), Some((c, d))) => Self::new_unchecked(a.min(c), b.max(d)),
        }
    }

    /// The greatest interval contained in both operands.
    pub fn meet(self, other: Self) -> Self {
        match (self.bounds, other.bounds) {
            (Some((a, b)), Some((c, d))) => {
                let lo = a.max(c);
                let hi = b.min(d);
                if lo <= hi {
                    Self::new_unchecked(canonical_zero(lo), canonical_zero(hi))
                } else {
                    Self::EMPTY
                }
            }
            _ => Self::EMPTY,
        }
    }

    /// The least interval contained in both operands, compared without signed-zero distinctions.
    pub fn total_cmp(self, other: Self) -> Ordering {
        match (self.bounds, other.bounds) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Less,
            (Some(_), None) => Ordering::Greater,
            (Some((a, b)), Some((c, d))) => float_cmp(a, c).then_with(|| float_cmp(b, d)),
        }
    }
}

impl PartialEq for Interval {
    fn eq(&self, other: &Self) -> bool {
        self.total_cmp(*other) == Ordering::Equal
    }
}

impl Eq for Interval {}

pub(crate) const fn canonical_zero(value: f64) -> f64 {
    if value == 0.0 { 0.0 } else { value }
}

fn float_cmp(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

#[cfg(test)]
mod tests {
    use super::Interval;

    #[test]
    fn empty_and_singletons_accept_and_refuse() -> Result<(), String> {
        let zero = Interval::singleton(-0.0).ok_or("finite zero")?;
        let one = Interval::singleton(1.0).ok_or("finite one")?;
        if !zero.contains(0.0) || !zero.contains(-0.0) || zero.contains(1.0) {
            return Err("signed zero membership".into());
        }
        if !Interval::EMPTY.is_empty() || Interval::EMPTY.contains(0.0) {
            return Err("empty membership".into());
        }
        if Interval::new(1.0, 0.0).is_some()
            || Interval::new(f64::INFINITY, f64::INFINITY).is_some()
        {
            return Err("invalid endpoints accepted".into());
        }
        if one.endpoints() != Some((1.0, 1.0)) {
            return Err("singleton endpoints".into());
        }
        Ok(())
    }

    #[test]
    fn join_and_meet_follow_the_interval_lattice() -> Result<(), String> {
        let a = Interval::new(-2.0, 1.0).ok_or("a")?;
        let b = Interval::new(0.0, 3.0).ok_or("b")?;
        if a.join(b).endpoints() != Some((-2.0, 3.0)) {
            return Err("join".into());
        }
        if a.meet(b).endpoints() != Some((0.0, 1.0)) {
            return Err("meet".into());
        }
        if a.meet(Interval::new(2.0, 4.0).ok_or("disjoint")?)
            .endpoints()
            .is_some()
        {
            return Err("disjoint meet".into());
        }
        if Interval::EMPTY.join(a) != a || Interval::EMPTY.meet(a) != Interval::EMPTY {
            return Err("empty identities".into());
        }
        Ok(())
    }
}
