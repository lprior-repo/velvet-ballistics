//! Byte-packed reservation. Each dimension has its own zero origin and ceiling.
//! Offsets address bytes (or microseconds), never a typed pointer. The host must
//! include padding, metadata and allocator overhead in its price schedule.
#![forbid(unsafe_code)]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verifier::verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    pub start: i64,
    pub end: i64,
    pub count: i64,
    pub stride: i64,
}

/// Append a fixed-stride region to the occupied prefix [0, used).
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(r => ensures
    r.is_some() == (0 <= used && 0 <= count && 1 <= stride <= u32::MAX &&
                    0 <= count * stride && used + count * stride <= limit),
    r.is_some() ==> r.unwrap().start == used && r.unwrap().count == count &&
                    r.unwrap().stride == stride && 0 <= used <= r.unwrap().end <= limit &&
                    r.unwrap().end == used + count * stride,
))]
pub fn segment(used: i64, count: i64, stride: i64, limit: i64) -> Option<Segment> {
    if used < 0 || count < 0 || stride <= 0 || stride > 4_294_967_295 {
        return None;
    }
    let amount = count.checked_mul(stride)?;
    if amount < 0 {
        return None;
    }
    let end = used.checked_add(amount)?;
    if end > limit {
        return None;
    }
    Some(Segment {
        start: used,
        end,
        count,
        stride,
    })
}

impl Segment {
    /// Check the whole descriptor before returning a half-open subrange.
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(r => ensures
        0 <= index < self.count && 1 <= self.stride <= u32::MAX && 0 <= self.start &&
            self.end == self.start + self.count * self.stride ==> r.is_some(),
        r.is_some() ==> 0 <= index < self.count && 1 <= self.stride <= u32::MAX &&
            0 <= self.start <= r.unwrap().0 < r.unwrap().1 <= self.end &&
            self.end == self.start + self.count * self.stride &&
            r.unwrap().0 == self.start + index * self.stride &&
            r.unwrap().1 == r.unwrap().0 + self.stride,
    ))]
    pub fn slot(&self, index: i64) -> Option<(i64, i64)> {
        if index < 0 || index >= self.count {
            return None;
        }
        let total = segment(self.start, self.count, self.stride, self.end)?;
        if total.end != self.end {
            return None;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            let i = index as int;
            let n = self.count as int;
            let k = self.stride as int;
            assert(0 <= i*k && i*k+k <= n*k) by(nonlinear_arith)
              requires 0 <= i < n, k > 0 {}
        }
        let prefix = segment(self.start, index, self.stride, self.end)?;
        let item = segment(prefix.end, 1, self.stride, self.end)?;
        Some((item.start, item.end))
    }
}

#[cfg(verus_keep_ghost)]
verus! {

proof fn slots_separate(s: Segment, i: int, j: int)
    requires
        0 <= i < j < s.count,
        s.stride > 0,
        0 <= s.start,
        s.end == s.start + s.count * s.stride,
    ensures
        s.start <= s.start + i * s.stride,
        s.start + i * s.stride + s.stride <= s.start + j * s.stride,
        s.start + j * s.stride + s.stride <= s.end,
{
    let k = s.stride as int;
    let n = s.count as int;
    assert(0 <= i * k && i * k + k <= j * k && j * k + k <= n * k) by (nonlinear_arith)
        requires
            0 <= i < j < n,
            k > 0,
    {}
}

} // verus!
#[cfg(verus_keep_ghost)]
verus! {

pub open spec fn valid(s: Segment) -> bool {
    0 <= s.start <= s.end && 0 <= s.count && 1 <= s.stride <= u32::MAX && s.end == s.start + s.count
        * s.stride
}

} // verus!
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(r => ensures
    r == (valid(*s) && s.start == start),
))]
fn follows(s: &Segment, start: i64) -> bool {
    match segment(start, s.count, s.stride, s.end) {
        Some(t) => t.end == s.end && t.start == s.start,
        None => false,
    }
}

/// Check the complete partition of journal bytes or elapsed microseconds.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(r => ensures
    r == (valid(layout[0]) && valid(layout[1]) && valid(layout[2]) &&
        layout[0].start == 0 && layout[0].end == layout[1].start &&
        layout[1].end == layout[2].start && layout[2].end == total <= limit),
    r ==> total == layout[0].count * layout[0].stride +
        layout[1].count * layout[1].stride + layout[2].count * layout[2].stride,
))]
pub fn three(layout: &[Segment; 3], total: i64, limit: i64) -> bool {
    let (a, b, c) = (&layout[0], &layout[1], &layout[2]);
    follows(a, 0) && follows(b, a.end) && follows(c, b.end) && c.end == total && total <= limit
}

/// Check all five memory regions, including empty regions.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(r => ensures
    r == (valid(layout[0]) && valid(layout[1]) && valid(layout[2]) &&
        valid(layout[3]) && valid(layout[4]) &&
        layout[0].start == 0 && layout[0].end == layout[1].start &&
        layout[1].end == layout[2].start && layout[2].end == layout[3].start &&
        layout[3].end == layout[4].start && layout[4].end == total <= limit),
    r ==> total == layout[0].count * layout[0].stride +
        layout[1].count * layout[1].stride + layout[2].count * layout[2].stride +
        layout[3].count * layout[3].stride + layout[4].count * layout[4].stride,
))]
pub fn five(layout: &[Segment; 5], total: i64, limit: i64) -> bool {
    let (a, b, c, d, e) = (&layout[0], &layout[1], &layout[2], &layout[3], &layout[4]);
    follows(a, 0)
        && follows(b, a.end)
        && follows(c, b.end)
        && follows(d, c.end)
        && follows(e, d.end)
        && e.end == total
        && total <= limit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_partition_gaps_aliases_and_bad_totals() {
        let row = |start, end, count, stride| Segment {
            start,
            end,
            count,
            stride,
        };
        let a = row(0, 8, 2, 4);
        let b = row(8, 8, 0, 64);
        let c = row(8, 9, 1, 1);
        let d = row(9, 12, 3, 1);
        let e = row(12, 14, 1, 2);
        let alias = row(7, 8, 1, 1);
        let gap = row(10, 13, 3, 1);
        assert!(three(&[a, b, c], 9, 9));
        assert!(!three(&[a, b, alias], 8, 9));
        assert!(!three(&[a, b, c], 8, 9));
        assert!(!three(&[a, b, c], 9, 8));
        assert!(!three(&[a, b, d], 12, 12));
        assert!(!three(&[c, d, e], 14, 14));
        assert!(five(&[a, b, c, d, e], 14, 15));
        assert!(!five(&[a, b, c, d, e], 15, 15));
        assert!(!five(&[a, b, c, d, e], 14, 13));
        assert!(!five(&[a, b, c, gap, e], 14, 14));
        assert!(!five(&[a, b, c, c, e], 14, 14));
        assert!(!five(&[a, b, c, d, Segment { count: 2, ..e }], 14, 14));
    }

    #[test]
    fn malformed_and_overflowing_segments() {
        for (start, count, stride, limit) in [
            (-1, 1, 1, 9),
            (0, -1, 1, 9),
            (0, 0, 1, -1),
            (0, 1, 0, 9),
            (0, 1, -1, 9),
            (0, 0, 4_294_967_296, 9),
            (1, i64::MAX, 1, i64::MAX),
            (0, i64::MAX, 2, i64::MAX),
            (9, 1, 1, 9),
            (10, 0, 1, 9),
        ] {
            assert!(segment(start, count, stride, limit).is_none());
        }
    }

    #[test]
    fn descriptor_must_match_entire_extent() {
        let s = Segment {
            start: 3,
            end: 15,
            count: 3,
            stride: 4,
        };
        assert_eq!(s.slot(0), Some((3, 7)));
        assert_eq!(s.slot(2), Some((11, 15)));
        assert_eq!(s.slot(3), None);
        assert_eq!(s.slot(-1), None);
        for forged in [
            Segment { start: -1, ..s },
            Segment { end: 14, ..s },
            Segment { end: 16, ..s },
            Segment {
                count: i64::MAX,
                ..s
            },
            Segment { stride: 0, ..s },
            Segment {
                stride: i64::MIN,
                ..s
            },
        ] {
            assert_eq!(forged.slot(0), None);
        }
    }

    #[test]
    fn maximum_exact_fit() {
        let last = 9_223_372_036_854_775_806;
        let extent = segment(0, i64::MAX, 1, i64::MAX);
        assert_eq!(extent.and_then(|s| s.slot(last)), Some((last, i64::MAX)));
        let empty = segment(i64::MAX, 0, 1, i64::MAX);
        assert!(empty.is_some());
        assert_eq!(empty.and_then(|s| s.slot(0)), None);
    }

    #[test]
    fn packed_segments_match_byte_walk() -> Result<(), &'static str> {
        for count in 0..=64 {
            for stride in 1..=64 {
                walk(count, stride)?;
            }
        }
        Ok(())
    }

    fn walk(count: i64, stride: i64) -> Result<(), &'static str> {
        let s = segment(17, count, stride, 8192).ok_or("reject")?;
        let mut cursor = 17_i64;
        for i in 0..count {
            let left = cursor;
            for _ in 0..stride {
                cursor = cursor.checked_add(1).ok_or("range")?;
            }
            if s.slot(i) != Some((left, cursor)) {
                return Err("slot");
            }
        }
        if s.end != cursor || s.slot(count).is_some() {
            return Err("end");
        }
        let short = cursor.checked_sub(1).ok_or("range")?;
        if segment(17, count, stride, short).is_some() {
            return Err("capacity");
        }
        Ok(())
    }
}
