//! Inclusive intervals of Unicode scalar values.

use std::collections::BTreeSet;

pub(super) const MAX_SCALAR: u32 = 0x10_ffff;
pub(super) const SURROGATE_START: u32 = 0xd800;
pub(super) const SURROGATE_END: u32 = 0xe000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct CharRange {
    pub lo: u32,
    pub hi: u32,
}

impl CharRange {
    pub(super) fn new(lo: u32, hi: u32) -> Option<Self> {
        if lo > hi
            || hi > MAX_SCALAR
            || (SURROGATE_START..SURROGATE_END).contains(&lo)
            || (SURROGATE_START..SURROGATE_END).contains(&hi)
            || (lo < SURROGATE_START && hi >= SURROGATE_END)
        {
            None
        } else {
            Some(Self { lo, hi })
        }
    }

    pub(super) fn singleton(c: char) -> Self {
        let value = u32::from(c);
        Self {
            lo: value,
            hi: value,
        }
    }

    pub(super) fn all() -> Vec<Self> {
        vec![
            Self {
                lo: 0,
                hi: SURROGATE_START - 1,
            },
            Self {
                lo: SURROGATE_END,
                hi: MAX_SCALAR,
            },
        ]
    }

    pub(super) fn contains(self, c: u32) -> bool {
        self.lo <= c && c <= self.hi
    }

    pub(super) fn len(self) -> u128 {
        u128::from(self.hi)
            .checked_sub(u128::from(self.lo))
            .and_then(|n| n.checked_add(1))
            .unwrap_or(0)
    }

    pub(super) fn intersect(self, other: Self) -> Option<Self> {
        CharRange::new(self.lo.max(other.lo), self.hi.min(other.hi))
    }
}

pub(super) fn normalize(ranges: Vec<CharRange>) -> Vec<CharRange> {
    let mut ranges = ranges;
    ranges.sort();
    let mut result: Vec<CharRange> = Vec::new();
    for range in ranges {
        let Some(last) = result.last_mut() else {
            result.push(range);
            continue;
        };
        let adjacent = last.hi.checked_add(1).is_some_and(|next| next == range.lo);
        if range.lo <= last.hi || adjacent {
            last.hi = last.hi.max(range.hi);
        } else {
            result.push(range);
        }
    }
    result
}

pub(super) fn complement(ranges: &[CharRange]) -> Vec<CharRange> {
    let mut result = Vec::new();
    let mut cursor = 0_u32;
    for range in normalize(ranges.to_vec()) {
        if cursor < range.lo {
            if let Some(next) = range.lo.checked_sub(1) {
                result.extend(scalar_interval(cursor, next).unwrap_or_default());
            }
        }
        cursor = match range.hi.checked_add(1) {
            Some(next) if next == SURROGATE_START => SURROGATE_END,
            Some(next) => next,
            None => return result,
        };
    }
    result.extend(scalar_interval(cursor, MAX_SCALAR).unwrap_or_default());
    result
}

/// Split the complete scalar alphabet at every supplied endpoint.
pub(super) fn partition(ranges: &[CharRange]) -> Vec<CharRange> {
    let mut endpoints = BTreeSet::from([
        0_u64,
        u64::from(SURROGATE_START),
        u64::from(SURROGATE_END),
        u64::from(MAX_SCALAR) + 1,
    ]);
    for range in ranges {
        endpoints.insert(u64::from(range.lo));
        endpoints.insert(u64::from(range.hi) + 1);
    }
    let mut result = Vec::new();
    let mut previous = None;
    for high in endpoints {
        if let Some(lo) = previous {
            if let (Ok(lo), Ok(high)) = (u32::try_from(lo), u32::try_from(high)) {
                if let Some(hi) = high.checked_sub(1) {
                    result.extend(scalar_interval(lo, hi).unwrap_or_default());
                }
            }
        }
        previous = Some(high);
    }
    result
}

pub(super) fn scalar_interval(lo: u32, hi: u32) -> Option<Vec<CharRange>> {
    if lo > hi || hi > MAX_SCALAR {
        return None;
    }
    let mut result = Vec::new();
    if lo < SURROGATE_START {
        if let Some(range) = CharRange::new(lo, hi.min(SURROGATE_START - 1)) {
            result.push(range);
        }
    }
    if hi >= SURROGATE_END {
        if let Some(range) = CharRange::new(lo.max(SURROGATE_END), hi) {
            result.push(range);
        }
    }
    (!result.is_empty()).then_some(result)
}

pub(super) fn utf8_width(c: u32) -> u64 {
    if c <= 0x7f {
        1
    } else if c <= 0x7ff {
        2
    } else if c <= 0xffff {
        3
    } else {
        4
    }
}

pub(super) fn utf8_ranges() -> Vec<CharRange> {
    vec![
        CharRange { lo: 0, hi: 0x7f },
        CharRange {
            lo: 0x80,
            hi: 0x7ff,
        },
        CharRange {
            lo: 0x800,
            hi: SURROGATE_START - 1,
        },
        CharRange {
            lo: SURROGATE_END,
            hi: 0xffff,
        },
        CharRange {
            lo: 0x1_0000,
            hi: MAX_SCALAR,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partition_is_complete_and_disjoint() -> Result<(), String> {
        for ranges in [
            Vec::new(),
            CharRange::all(),
            vec![CharRange::singleton('a'), CharRange::singleton('z')],
            vec![CharRange {
                lo: 0x7f,
                hi: 0x800,
            }],
        ] {
            let parts = partition(&ranges);
            let total = parts
                .iter()
                .try_fold(0_u128, |sum, range| sum.checked_add(range.len()))
                .ok_or("overflow")?;
            if total != 1_112_064 {
                return Err("alphabet partition has the wrong cardinality".into());
            }
            for (index, left) in parts.iter().enumerate() {
                for right in parts.iter().skip(index.saturating_add(1)) {
                    if left.intersect(*right).is_some() {
                        return Err("partition ranges overlap".into());
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn surrogate_boundaries_and_complement() -> Result<(), String> {
        let around = scalar_interval(0xd7ff, 0xe000).ok_or("valid interval")?;
        if around.len() != 2 || complement(&complement(&around)) != around {
            return Err("surrogate split or double complement mismatch".into());
        }
        Ok(())
    }
}
