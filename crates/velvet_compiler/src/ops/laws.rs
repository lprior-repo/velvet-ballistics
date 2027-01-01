//! Order-type exhaustion for the closed lattice primitives.
//!
//! Four chain arguments contain at most four distinct integers. Replacing
//! each by its rank among these integers preserves all expressions composed
//! of min, max and equality. For bit masks each coordinate is independent.
//! Consequently 4^4 and 2^4 representatives suffice, regardless of height.

#[derive(Clone, Copy)]
pub(super) enum Join {
    Min,
    Max,
    Union,
    Intersect,
}

impl Join {
    pub(super) fn parse(op: &str) -> Result<Self, &'static str> {
        match op {
            "min" => Ok(Self::Min),
            "max" => Ok(Self::Max),
            "union" => Ok(Self::Union),
            "intersect" => Ok(Self::Intersect),
            _ => Err("E_MONOTONE"),
        }
    }

    pub(super) fn bitwise(self) -> bool {
        matches!(self, Self::Union | Self::Intersect)
    }

    fn join(self, a: u8, b: u8) -> u8 {
        match self {
            Self::Min => a.min(b),
            Self::Max => a.max(b),
            Self::Union => a | b,
            Self::Intersect => a & b,
        }
    }

    fn below(self, a: u8, b: u8) -> bool {
        match self {
            Self::Min | Self::Intersect => a >= b,
            Self::Max | Self::Union => a <= b,
        }
    }

    fn laws(self, [a, b, c, d]: [u8; 4]) -> bool {
        let ab = self.join(a, b);
        let cd = self.join(c, d);
        let increase = self.below(a, c) && self.below(b, d);
        let upper = self.below(a, c) && self.below(b, c);
        ab == self.join(b, a)
            && self.join(ab, c) == self.join(a, self.join(b, c))
            && self.join(a, a) == a
            && self.below(a, ab)
            && self.below(b, ab)
            && (!increase || self.below(ab, cd))
            && (!upper || self.below(ab, c))
    }

    pub(super) fn check(self) -> Result<(), &'static str> {
        let n = if self.bitwise() { 2 } else { 4 };
        let pairs = (0..n).flat_map(|a| (0..n).map(move |b| [a, b]));
        for [a, b] in pairs.clone() {
            for [c, d] in pairs.clone() {
                if !self.laws([a, b, c, d]) {
                    return Err("E_JOIN_LAW");
                }
            }
        }
        Ok(())
    }
}
