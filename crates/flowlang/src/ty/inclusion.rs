//! Inclusion by join-free alternative coverage.
use std::collections::BTreeMap;

use crate::ast::Presence;
use crate::diag::Phase;

use super::scalar;
use super::text::{PatternLang, TextLanguage, language};
use super::{Alt, Len, MAX_ALTERNATIVES, Range, Record, Text, Ty};

pub(crate) fn is_subset(left: &Ty, right: &Ty) -> Phase<bool> {
    if left.alts.len() > MAX_ALTERNATIVES || right.alts.len() > MAX_ALTERNATIVES {
        return Err(super::unproved(super::no_span(), "inclusion alternatives"));
    }
    if left.alts.is_empty() {
        return Ok(true);
    }
    if right.alts.is_empty() {
        return Ok(false);
    }
    for alt in &left.alts {
        if !covered(alt, &right.alts)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether one join-free alternative is covered by a union. The pairwise fast
/// path handles the usual case; product kinds are covered by distributing their
/// meets over the right-hand alternatives.
fn covered(left: &Alt, right: &[Alt]) -> Phase<bool> {
    if right.iter().any(|alt| alt == left) {
        return Ok(true);
    }
    if right.len() == 1 {
        return alt_is_subset(left, &right[0]);
    }
    // A top right alternative covers everything. For disjoint kinds, pairwise
    // inclusion is exact. Refined unions use residual subtraction below.
    if right.iter().any(|alt| matches!(alt, Alt::Top)) {
        return Ok(true);
    }
    if same_kind(left, right) {
        let mut residuals = vec![left.clone()];
        for other in right {
            let mut next = Vec::new();
            for residual in &residuals {
                next.extend(subtract(residual, other)?);
            }
            residuals = next;
            if residuals.is_empty() {
                return Ok(true);
            }
            if residuals.len() > MAX_ALTERNATIVES {
                return Err(super::unproved(super::no_span(), "inclusion residuals"));
            }
        }
        return Ok(residuals.is_empty());
    }
    Ok(false)
}

fn same_kind(left: &Alt, right: &[Alt]) -> bool {
    right
        .iter()
        .all(|other| std::mem::discriminant(left) == std::mem::discriminant(other))
}

pub(crate) fn alt_is_subset(left: &Alt, right: &Alt) -> Phase<bool> {
    use Alt::*;
    match (left, right) {
        (_, Top) | (Pending(_), _) => Ok(true),
        (Top, _) | (_, Pending(_)) => Ok(false),
        (Null, Null) | (Unit, Unit) => Ok(true),
        (Bool(a), Bool(b)) => Ok(b.is_none() || a == b),
        (
            Int {
                ranges: ar,
                siblings: as_,
                ..
            },
            Int {
                ranges: br,
                siblings: bs,
                ..
            },
        ) => Ok(ranges_subset(ar, br) && siblings_subset(as_, bs)),
        (
            Instant {
                ranges: ar,
                siblings: as_,
            },
            Instant {
                ranges: br,
                siblings: bs,
            },
        ) => Ok(ranges_subset(ar, br) && siblings_subset(as_, bs)),
        (Float { ranges: ar, .. }, Float { ranges: br, .. }) => Ok(floats_subset(ar, br)),
        (Str { text: a, len: al }, Str { text: b, len: bl }) => {
            if !len_subset(al, bl) {
                return Ok(false);
            }
            let a = language::<PatternLang>(a, al)
                .map_err(|error| error.finding(super::no_span(), "text inclusion"))?;
            let b = language::<PatternLang>(b, bl)
                .map_err(|error| error.finding(super::no_span(), "text inclusion"))?;
            a.is_subset(&b)
                .map_err(|error| error.finding(super::no_span(), "text inclusion"))
        }
        (Bytes { len: a }, Bytes { len: b }) => Ok(len_subset(a, b)),
        (List { item: ai, len: al }, List { item: bi, len: bl }) => {
            if !len_subset(al, bl) {
                return Ok(false);
            }
            if al.ranges.iter().all(|range| range.lo > 0) {
                ai.is_subset(bi)
            } else {
                ai.is_subset(bi)
            }
        }
        (
            Dict {
                key: ak,
                value: av,
                len: al,
            },
            Dict {
                key: bk,
                value: bv,
                len: bl,
            },
        ) => Ok(len_subset(al, bl) && ak.is_subset(bk)? && av.is_subset(bv)?),
        (Tuple(a), Tuple(b)) => {
            if a.len() != b.len() {
                return Ok(false);
            }
            for (a, b) in a.iter().zip(b) {
                if !a.is_subset(b)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        (Record(a), Record(b)) => record_subset(a, b),
        (Option(a), Option(b)) => a.is_subset(b),
        (Result(aok, aerr), Result(bok, berr)) => Ok(aok.is_subset(bok)? && aerr.is_subset(berr)?),
        (Variant(a), Variant(b)) => {
            for (name, payload) in a {
                let Some((_, other)) = b.iter().find(|(candidate, _)| candidate == name) else {
                    return Ok(false);
                };
                if !payload.is_subset(other)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        _ => Ok(false),
    }
}

fn ranges_subset(left: &[Range], right: &[Range]) -> bool {
    left.iter()
        .all(|a| right.iter().any(|b| b.lo <= a.lo && a.hi <= b.hi))
}

fn floats_subset(left: &[super::FloatRange], right: &[super::FloatRange]) -> bool {
    left.iter()
        .all(|a| right.iter().any(|b| scalar::float_subset(*a, *b)))
}

pub(crate) fn len_subset(left: &Len, right: &Len) -> bool {
    left.ranges.iter().all(|a| {
        right.ranges.iter().any(|b| {
            b.lo <= a.lo
                && match (a.hi, b.hi) {
                    (_, None) => true,
                    (Some(a), Some(b)) => a <= b,
                    (None, Some(_)) => false,
                }
        })
    })
}

fn siblings_subset(left: &[super::Sibling], right: &[super::Sibling]) -> bool {
    // Independent constraints are sufficient but not necessary. Record inclusion
    // uses shortest paths for transitive sibling consequences.
    right.iter().all(|required| left.contains(required))
}

fn record_subset(left: &Record, right: &Record) -> Phase<bool> {
    if right.open && !left.open {
        // A closed left record is included in an open right record when all its
        // fields satisfy the right constraints; absence on the right is fine.
    } else if left.open && !right.open {
        return Ok(false);
    }
    for (name, required) in &right.fields {
        match left.fields.get(name) {
            Some(actual) => {
                if presence_rank(actual.presence) > presence_rank(required.presence) {
                    return Ok(false);
                }
                if actual.wire != required.wire || !actual.ty.is_subset(&required.ty)? {
                    return Ok(false);
                }
            }
            None if required.presence == Presence::Optional => {}
            None if right.open => {}
            None => return Ok(false),
        }
    }
    for (name, actual) in &left.fields {
        if right.fields.contains_key(name) {
            continue;
        }
        if !right.open {
            return Ok(false);
        }
        if let Some(rest) = &right.rest {
            let key = Ty::one(Alt::Str {
                text: Text::Literal(name.clone()),
                len: Len::exact(name.len() as u64),
            });
            if !key.is_subset(&rest.key)? || !actual.ty.is_subset(&rest.value)? {
                return Ok(false);
            }
        }
    }
    if left.open && right.open {
        match (&left.rest, &right.rest) {
            (_, None) => {}
            (Some(actual), Some(required)) => {
                if !actual.key.is_subset(&required.key)?
                    || !actual.value.is_subset(&required.value)?
                {
                    return Ok(false);
                }
            }
            (None, Some(_)) => return Ok(false),
        }
    }
    len_subset(&left.len, &right.len)
        .then_some(())
        .map_or(Ok(false), |_| sibling_record_subset(left, right))
}

fn presence_rank(presence: Presence) -> u8 {
    match presence {
        Presence::Supplied => 0,
        Presence::Plain => 1,
        Presence::Optional => 2,
    }
}

fn sibling_record_subset(left: &Record, right: &Record) -> Phase<bool> {
    let fields: BTreeMap<String, Range> = right
        .fields
        .iter()
        .filter_map(|(name, field)| {
            field.ty.alts.first().and_then(|alt| match alt {
                Alt::Int { ranges, .. } | Alt::Instant { ranges, .. } if ranges.len() == 1 => {
                    ranges.first().map(|range| (name.clone(), *range))
                }
                _ => None,
            })
        })
        .collect();
    let assumed = sibling_map(left);
    let required = sibling_map(right);
    super::siblings::implies(&fields, &assumed, &required)
}

fn sibling_map(record: &Record) -> BTreeMap<String, Vec<super::Sibling>> {
    let mut result = BTreeMap::new();
    for (name, field) in &record.fields {
        for alt in &field.ty.alts {
            let siblings = match alt {
                Alt::Int { siblings, .. } | Alt::Instant { siblings, .. } => siblings,
                _ => continue,
            };
            result
                .entry(name.clone())
                .or_insert_with(Vec::new)
                .extend(siblings.iter().cloned());
        }
    }
    result
}

/// Remove `right` from `left`, returning a bounded union of residuals.
fn subtract(left: &Alt, right: &Alt) -> Phase<Vec<Alt>> {
    use Alt::*;
    if alt_is_subset(left, right)? {
        return Ok(Vec::new());
    }
    match (left, right) {
        (
            Int {
                ranges,
                siblings,
                lo_written,
                hi_written,
            },
            Int { ranges: remove, .. },
        ) => {
            let mut result = Vec::new();
            for range in ranges {
                let mut pieces = vec![*range];
                for excluded in remove {
                    let mut next = Vec::new();
                    for piece in pieces {
                        if excluded.hi < piece.lo || excluded.lo > piece.hi {
                            next.push(piece);
                            continue;
                        }
                        if let Some(hi) = excluded.lo.checked_sub(1).filter(|hi| piece.lo <= *hi) {
                            next.push(Range { lo: piece.lo, hi });
                        }
                        if let Some(lo) = excluded.hi.checked_add(1).filter(|lo| *lo <= piece.hi) {
                            next.push(Range { lo, hi: piece.hi });
                        }
                    }
                    pieces = next;
                }
                for piece in pieces {
                    result.push(Int {
                        ranges: vec![piece],
                        siblings: siblings.clone(),
                        lo_written: *lo_written,
                        hi_written: *hi_written,
                    });
                }
            }
            Ok(result)
        }
        (Bytes { len }, Bytes { len: remove }) => Ok(len_residual(len, remove)
            .into_iter()
            .map(|len| Bytes { len })
            .collect()),
        (
            List { item, len },
            List {
                item: remove,
                len: remove_len,
            },
        ) => {
            let mut result: Vec<Alt> = len_residual(len, remove_len)
                .into_iter()
                .map(|len| List {
                    item: item.clone(),
                    len,
                })
                .collect();
            if !item.is_subset(remove)? {
                result.push(List {
                    item: item.clone(),
                    len: len.clone(),
                });
            }
            Ok(result)
        }
        _ => Ok(vec![left.clone()]),
    }
}

fn len_residual(left: &Len, right: &Len) -> Vec<Len> {
    let mut result = Vec::new();
    for range in &left.ranges {
        let mut pieces = vec![range.clone()];
        for excluded in &right.ranges {
            let mut next = Vec::new();
            for piece in pieces {
                let piece_hi = piece.hi.unwrap_or(u64::MAX);
                let excluded_hi = excluded.hi.unwrap_or(u64::MAX);
                if excluded_hi < piece.lo || excluded.lo > piece_hi {
                    next.push(piece);
                    continue;
                }
                if let Some(hi) = excluded.lo.checked_sub(1).filter(|hi| piece.lo <= *hi) {
                    next.push(super::LenRange {
                        lo: piece.lo,
                        hi: Some(hi),
                    });
                }
                if excluded.hi.is_some() {
                    if let Some(lo) = excluded_hi.checked_add(1).filter(|lo| *lo <= piece_hi) {
                        next.push(super::LenRange { lo, hi: piece.hi });
                    }
                }
            }
            pieces = next;
        }
        for piece in pieces {
            result.push(Len {
                ranges: vec![piece],
                len_written: left.len_written,
            });
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_union_coverage_uses_residuals() {
        let left = Ty::int(0, 10);
        let right = Ty {
            alts: vec![
                Ty::int(0, 4).alts[0].clone(),
                Ty::int(5, 10).alts[0].clone(),
            ],
            default: None,
        };
        assert_eq!(left.is_subset(&right).ok(), Some(true));
    }

    #[test]
    fn unbounded_length_is_not_empty() {
        let len = Len {
            ranges: vec![crate::ty::LenRange {
                lo: u64::MAX,
                hi: None,
            }],
            len_written: true,
        };
        assert!(len.contains(u64::MAX));
        assert!(!scalar::len_is_empty(&len));
    }
}
