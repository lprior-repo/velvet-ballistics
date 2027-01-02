//! Scalar range arithmetic. Integer and length endpoints are inclusive.
use crate::ast::RelOp;

use super::{FloatRange, LenRange, Range};

pub(crate) const INT_LO: i64 = i64::MIN;
pub(crate) const INT_HI: i64 = i64::MAX;
pub(crate) const INSTANT_LO: i64 = -62_135_596_800;
pub(crate) const INSTANT_HI: i64 = 253_402_300_799;

pub(crate) fn int_range(op: RelOp, value: i64) -> Vec<Range> {
    match op {
        RelOp::Eq => vec![Range {
            lo: value,
            hi: value,
        }],
        RelOp::Ne => vec![Range {
            lo: INT_LO,
            hi: INT_HI,
        }],
        RelOp::Le => vec![Range {
            lo: INT_LO,
            hi: value,
        }],
        RelOp::Ge => vec![Range {
            lo: value,
            hi: INT_HI,
        }],
        RelOp::Lt => value
            .checked_sub(1)
            .map_or_else(Vec::new, |hi| vec![Range { lo: INT_LO, hi }]),
        RelOp::Gt => value
            .checked_add(1)
            .map_or_else(Vec::new, |lo| vec![Range { lo, hi: INT_HI }]),
    }
}

pub(crate) fn instant_range(op: RelOp, value: i64) -> Vec<Range> {
    int_range(op, value)
        .into_iter()
        .filter_map(|range| {
            let lo = range.lo.max(INSTANT_LO);
            let hi = range.hi.min(INSTANT_HI);
            (lo <= hi).then_some(Range { lo, hi })
        })
        .collect()
}

pub(crate) fn float_range(op: RelOp, value: f64) -> Vec<FloatRange> {
    let range = match op {
        RelOp::Eq => FloatRange {
            lo: value,
            hi: value,
            lo_open: false,
            hi_open: false,
        },
        RelOp::Ne => {
            return vec![
                FloatRange {
                    lo: f64::NEG_INFINITY,
                    hi: value,
                    lo_open: false,
                    hi_open: true,
                },
                FloatRange {
                    lo: value,
                    hi: f64::INFINITY,
                    lo_open: true,
                    hi_open: false,
                },
            ];
        }
        RelOp::Le | RelOp::Ge | RelOp::Lt | RelOp::Gt => FloatRange {
            lo: if matches!(op, RelOp::Ge | RelOp::Gt) {
                value
            } else {
                f64::NEG_INFINITY
            },
            hi: if matches!(op, RelOp::Le | RelOp::Lt) {
                value
            } else {
                f64::INFINITY
            },
            lo_open: matches!(op, RelOp::Gt),
            hi_open: matches!(op, RelOp::Lt),
        },
    };
    vec![range]
}

pub(crate) fn intersect_ranges(left: &[Range], right: &[Range]) -> Vec<Range> {
    let mut result = Vec::new();
    for a in left {
        for b in right {
            let lo = a.lo.max(b.lo);
            let hi = a.hi.min(b.hi);
            if lo <= hi {
                result.push(Range { lo, hi });
            }
        }
    }
    normalize_ranges(result)
}

pub(crate) fn remove_point(ranges: &[Range], value: i64) -> Vec<Range> {
    let mut result = Vec::new();
    for range in ranges {
        if value < range.lo || value > range.hi {
            result.push(*range);
            continue;
        }
        if let Some(hi) = value.checked_sub(1).filter(|hi| range.lo <= *hi) {
            result.push(Range { lo: range.lo, hi });
        }
        if let Some(lo) = value.checked_add(1).filter(|lo| *lo <= range.hi) {
            result.push(Range { lo, hi: range.hi });
        }
    }
    normalize_ranges(result)
}

pub(crate) fn normalize_ranges(ranges: Vec<Range>) -> Vec<Range> {
    let mut sorted = ranges;
    sorted.sort_by_key(|range| (range.lo, range.hi));
    let mut result: Vec<Range> = Vec::new();
    for range in sorted {
        let Some(last) = result.last_mut() else {
            result.push(range);
            continue;
        };
        let adjacent = last.hi.checked_add(1).is_some_and(|next| next >= range.lo);
        if range.lo <= last.hi || adjacent {
            last.hi = last.hi.max(range.hi);
        } else {
            result.push(range);
        }
    }
    result.retain(|range| range.lo <= range.hi);
    result
}

pub(crate) fn intersect_floats(left: &[FloatRange], right: &[FloatRange]) -> Vec<FloatRange> {
    let mut result = Vec::new();
    for a in left {
        for b in right {
            let (lo, lo_open) = lower_end(*a, *b);
            let (hi, hi_open) = upper_end(*a, *b);
            if lo < hi || (lo == hi && !lo_open && !hi_open) {
                result.push(FloatRange {
                    lo,
                    hi,
                    lo_open,
                    hi_open,
                });
            }
        }
    }
    normalize_floats(result)
}

pub(crate) fn remove_float_point(ranges: &[FloatRange], value: f64) -> Vec<FloatRange> {
    let mut result = Vec::new();
    for range in ranges {
        if !float_contains(*range, value) {
            result.push(*range);
            continue;
        }
        if range.lo < value {
            result.push(FloatRange {
                lo: range.lo,
                hi: value,
                lo_open: range.lo_open,
                hi_open: true,
            });
        }
        if value < range.hi {
            result.push(FloatRange {
                lo: value,
                hi: range.hi,
                lo_open: true,
                hi_open: range.hi_open,
            });
        }
    }
    normalize_floats(result)
}

fn normalize_floats(mut ranges: Vec<FloatRange>) -> Vec<FloatRange> {
    ranges.retain(|range| {
        range.lo < range.hi || (range.lo == range.hi && !range.lo_open && !range.hi_open)
    });
    ranges.sort_by(|a, b| a.lo.total_cmp(&b.lo).then(a.hi.total_cmp(&b.hi)));
    let mut normalized: Vec<FloatRange> = Vec::new();
    for range in ranges {
        let Some(last) = normalized.last_mut() else {
            normalized.push(range);
            continue;
        };
        let overlaps =
            range.lo < last.hi || (range.lo == last.hi && !(last.hi_open && range.lo_open));
        if overlaps {
            if range.hi > last.hi || (range.hi == last.hi && !range.hi_open) {
                last.hi = range.hi;
                last.hi_open = range.hi_open;
            }
        } else {
            normalized.push(range);
        }
    }
    normalized
}

pub(crate) fn parse_instant(text: &str) -> Option<i64> {
    if text.len() != 20
        || !text.ends_with('Z')
        || text.get(4..5)? != "-"
        || text.get(7..8)? != "-"
        || text.get(10..11)? != "T"
        || text.get(13..14)? != ":"
        || text.get(16..17)? != ":"
    {
        return None;
    }
    fn number(text: &str, start: usize, len: usize) -> Option<i64> {
        let end = start.checked_add(len)?;
        text.get(start..end)?.parse().ok()
    }
    let year = number(text, 0, 4)?;
    let month = number(text, 5, 2)?;
    let day = number(text, 8, 2)?;
    let hour = number(text, 11, 2)?;
    let minute = number(text, 14, 2)?;
    let second = number(text, 17, 2)?;
    if !(1..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let max_day = *month_days.get(usize::try_from(month - 1).ok()?)?;
    if day < 1 || day > max_day {
        return None;
    }
    let days_before_year = |y: i64| (y - 1) * 365 + (y - 1) / 4 - (y - 1) / 100 + (y - 1) / 400;
    let mut days = days_before_year(year);
    for prior in 0..month - 1 {
        days = days.checked_add(i64::from(*month_days.get(usize::try_from(prior).ok()?)?))?;
    }
    days = days.checked_add(day - 1)?;
    let epoch_days = days.checked_sub(days_before_year(1970))?;
    epoch_days
        .checked_mul(86_400)?
        .checked_add(hour * 3_600 + minute * 60 + second)
}

fn lower_end(a: FloatRange, b: FloatRange) -> (f64, bool) {
    match a.lo.total_cmp(&b.lo) {
        std::cmp::Ordering::Greater => (a.lo, a.lo_open),
        std::cmp::Ordering::Less => (b.lo, b.lo_open),
        std::cmp::Ordering::Equal => (a.lo, a.lo_open || b.lo_open),
    }
}

fn upper_end(a: FloatRange, b: FloatRange) -> (f64, bool) {
    match a.hi.total_cmp(&b.hi) {
        std::cmp::Ordering::Less => (a.hi, a.hi_open),
        std::cmp::Ordering::Greater => (b.hi, b.hi_open),
        std::cmp::Ordering::Equal => (a.hi, a.hi_open || b.hi_open),
    }
}

pub(crate) fn float_contains(range: FloatRange, value: f64) -> bool {
    let lower = if range.lo_open {
        value > range.lo
    } else {
        value >= range.lo
    };
    let upper = if range.hi_open {
        value < range.hi
    } else {
        value <= range.hi
    };
    lower && upper
}

pub(crate) fn float_subset(a: FloatRange, b: FloatRange) -> bool {
    let lower = a.lo > b.lo || (a.lo == b.lo && (!a.lo_open || b.lo_open));
    let upper = a.hi < b.hi || (a.hi == b.hi && (!a.hi_open || b.hi_open));
    lower && upper
}

pub(crate) fn len_bounds(op: RelOp, value: u64) -> Vec<LenRange> {
    match op {
        RelOp::Eq => vec![LenRange {
            lo: value,
            hi: Some(value),
        }],
        RelOp::Ne => {
            let mut ranges = Vec::new();
            if let Some(hi) = value.checked_sub(1) {
                ranges.push(LenRange {
                    lo: 0,
                    hi: Some(hi),
                });
            }
            if let Some(lo) = value.checked_add(1) {
                ranges.push(LenRange { lo, hi: None });
            }
            ranges
        }
        RelOp::Le => vec![LenRange {
            lo: 0,
            hi: Some(value),
        }],
        RelOp::Lt => value.checked_sub(1).map_or_else(Vec::new, |hi| {
            vec![LenRange {
                lo: 0,
                hi: Some(hi),
            }]
        }),
        RelOp::Ge => vec![LenRange {
            lo: value,
            hi: None,
        }],
        RelOp::Gt => value
            .checked_add(1)
            .map_or_else(Vec::new, |lo| vec![LenRange { lo, hi: None }]),
    }
}

pub(crate) fn intersect_lens(a: &super::Len, b: &super::Len) -> super::Len {
    let mut ranges = Vec::new();
    for left in &a.ranges {
        for right in &b.ranges {
            let lo = left.lo.max(right.lo);
            let hi = match (left.hi, right.hi) {
                (Some(x), Some(y)) => Some(x.min(y)),
                (Some(x), None) => Some(x),
                (None, Some(y)) => Some(y),
                (None, None) => None,
            };
            if hi.is_none_or(|end| lo <= end) {
                ranges.push(LenRange { lo, hi });
            }
        }
    }
    normalize_lens(ranges, a.len_written || b.len_written)
}

pub(crate) fn normalize_lens(mut ranges: Vec<LenRange>, len_written: bool) -> super::Len {
    ranges.sort_by(|a, b| (a.lo, a.hi).cmp(&(b.lo, b.hi)));
    let mut result: Vec<LenRange> = Vec::new();
    for range in ranges {
        if range.hi.is_some_and(|hi| hi < range.lo) {
            continue;
        }
        let Some(last) = result.last_mut() else {
            result.push(range);
            continue;
        };
        let overlaps = range.lo <= last.hi.unwrap_or(u64::MAX);
        let adjacent = last
            .hi
            .is_some_and(|hi| hi.checked_add(1).is_some_and(|next| next >= range.lo));
        if overlaps || adjacent {
            last.hi = match (last.hi, range.hi) {
                (None, _) | (_, None) => None,
                (Some(a), Some(b)) => Some(a.max(b)),
            };
        } else {
            result.push(range);
        }
    }
    super::Len {
        ranges: result,
        len_written,
    }
}

pub(crate) fn len_is_empty(len: &super::Len) -> bool {
    len.ranges.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_integer_bounds_do_not_wrap() {
        assert!(int_range(RelOp::Lt, i64::MIN).is_empty());
        assert!(int_range(RelOp::Gt, i64::MAX).is_empty());
    }

    #[test]
    fn excluding_a_point_splits_an_interval() {
        let result = remove_point(&[Range { lo: 0, hi: 10 }], 5);
        assert_eq!(
            result,
            vec![Range { lo: 0, hi: 4 }, Range { lo: 6, hi: 10 }]
        );
    }

    #[test]
    fn excluding_a_float_point_splits_an_interval() {
        let result = remove_float_point(
            &[FloatRange {
                lo: 0.0,
                hi: 10.0,
                lo_open: false,
                hi_open: false,
            }],
            5.0,
        );
        assert_eq!(result.len(), 2);
        assert!(result.iter().all(|range| !float_contains(*range, 5.0)));
    }

    #[test]
    fn instant_kind_has_finite_endpoints() {
        let ranges = instant_range(RelOp::Ge, 0);
        let Some(range) = ranges.first() else { return };
        assert_eq!(range.lo, 0);
        assert_eq!(range.hi, INSTANT_HI);
        assert_eq!(parse_instant("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_instant("2023-02-29T00:00:00Z"), None);
        assert_eq!(parse_instant("2024-02-29T00:00:00Z"), Some(1_709_164_800));
    }
}
