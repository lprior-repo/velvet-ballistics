//! Meet and join, including CUE default-pair rules and record/dictionary meets.
use std::collections::BTreeSet;

use crate::ast::{Presence, RelOp};
use crate::diag::Phase;

use super::scalar;
use super::text::{PatternLang, TextLanguage, language};
use super::{
    Alt, Bound, Constraint, Field, Len, MAX_ALTERNATIVES, Record, RecordRest, Sibling, Text, Ty,
};

pub(crate) fn meet(left: &Ty, right: &Ty) -> Phase<Ty> {
    let values = meet_values(left, right)?;
    let default = match (&left.default, &right.default) {
        (None, None) => None,
        (Some(default), None) => Some(
            meet_values(
                &Ty {
                    alts: default.clone(),
                    default: None,
                },
                right,
            )?
            .alts,
        ),
        (None, Some(default)) => Some(
            meet_values(
                left,
                &Ty {
                    alts: default.clone(),
                    default: None,
                },
            )?
            .alts,
        ),
        (Some(a), Some(b)) => Some(
            meet_values(
                &Ty {
                    alts: a.clone(),
                    default: None,
                },
                &Ty {
                    alts: b.clone(),
                    default: None,
                },
            )?
            .alts,
        ),
    };
    Ok(Ty {
        alts: values.alts,
        default,
    })
}

fn meet_values(left: &Ty, right: &Ty) -> Phase<Ty> {
    if left.alts.len().saturating_mul(right.alts.len()) > MAX_ALTERNATIVES {
        return Err(super::unproved(super::no_span(), "meet alternatives"));
    }
    let mut alts = Vec::new();
    for a in &left.alts {
        for b in &right.alts {
            alts.extend(meet_alt(a, b)?);
        }
    }
    Ok(Ty {
        alts: normalize_exact(alts),
        default: None,
    })
}

pub(crate) fn join(left: &Ty, right: &Ty) -> Phase<Ty> {
    let values = join_values(left, right)?;
    let default = match (&left.default, &right.default) {
        (None, None) => None,
        (Some(a), Some(b)) => Some(
            join_values(
                &Ty {
                    alts: a.clone(),
                    default: None,
                },
                &Ty {
                    alts: b.clone(),
                    default: None,
                },
            )?
            .alts,
        ),
        (Some(a), None) => Some(normalize_exact(a.clone())),
        (None, Some(b)) => Some(normalize_exact(b.clone())),
    };
    Ok(Ty {
        alts: values.alts,
        default,
    })
}

fn join_values(left: &Ty, right: &Ty) -> Phase<Ty> {
    let candidates = normalize_exact(left.alts.iter().chain(&right.alts).cloned().collect());
    if candidates.len() > MAX_ALTERNATIVES {
        return Err(super::unproved(super::no_span(), "join alternatives"));
    }
    let mut kept: Vec<Alt> = Vec::new();
    for (index, candidate) in candidates.iter().enumerate() {
        let mut absorbed = false;
        for (other_index, other) in candidates.iter().enumerate() {
            if index == other_index {
                continue;
            }
            // Equal alternatives were removed above. On inclusion in both directions,
            // retain the first deterministically rather than dropping both.
            if other_index < index && other == candidate {
                absorbed = true;
                break;
            }
            if super::inclusion::alt_is_subset(candidate, other)? {
                if super::inclusion::alt_is_subset(other, candidate)? && other_index > index {
                    continue;
                }
                absorbed = true;
                break;
            }
        }
        if !absorbed {
            kept.push(candidate.clone());
        }
    }
    if kept.len() > MAX_ALTERNATIVES {
        return Err(super::unproved(super::no_span(), "join alternatives"));
    }
    Ok(Ty {
        alts: kept,
        default: None,
    })
}

fn normalize_exact(alts: Vec<Alt>) -> Vec<Alt> {
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for alt in alts {
        let key = format!("{alt:?}");
        if seen.insert(key) {
            result.push(alt);
        }
    }
    result
}

fn meet_alt(a: &Alt, b: &Alt) -> Phase<Vec<Alt>> {
    use Alt::*;
    match (a, b) {
        (Top, other) | (other, Top) => Ok(vec![other.clone()]),
        (Pending(a), Pending(b)) => Ok(vec![Pending(a.iter().chain(b).cloned().collect())]),
        (Pending(constraints), concrete) | (concrete, Pending(constraints)) => {
            apply_constraints(concrete, constraints).map(|alt| alt.into_iter().collect())
        }
        (Null, Null) | (Unit, Unit) => Ok(vec![a.clone()]),
        (Bool(a), Bool(b)) => Ok(match (a, b) {
            (None, value) | (value, None) => vec![Bool(*value)],
            (Some(a), Some(b)) if a == b => vec![Bool(Some(*a))],
            _ => Vec::new(),
        }),
        (
            Int {
                ranges: ar,
                siblings: as_,
                lo_written: al,
                hi_written: ah,
            },
            Int {
                ranges: br,
                siblings: bs,
                lo_written: bl,
                hi_written: bh,
            },
        ) => {
            let ranges = scalar::intersect_ranges(ar, br);
            Ok((!ranges.is_empty())
                .then(|| {
                    vec![Int {
                        ranges,
                        siblings: merge_siblings(as_, bs),
                        lo_written: *al || *bl,
                        hi_written: *ah || *bh,
                    }]
                })
                .unwrap_or_default())
        }
        (
            Instant {
                ranges: ar,
                siblings: as_,
            },
            Instant {
                ranges: br,
                siblings: bs,
            },
        ) => {
            let ranges = scalar::intersect_ranges(ar, br);
            Ok((!ranges.is_empty())
                .then(|| {
                    vec![Instant {
                        ranges,
                        siblings: merge_siblings(as_, bs),
                    }]
                })
                .unwrap_or_default())
        }
        (
            Float {
                ranges: ar,
                lo_written: al,
                hi_written: ah,
            },
            Float {
                ranges: br,
                lo_written: bl,
                hi_written: bh,
            },
        ) => {
            let ranges = scalar::intersect_floats(ar, br);
            Ok((!ranges.is_empty())
                .then(|| {
                    vec![Float {
                        ranges,
                        lo_written: *al || *bl,
                        hi_written: *ah || *bh,
                    }]
                })
                .unwrap_or_default())
        }
        (Str { text: a, len: al }, Str { text: b, len: bl }) => meet_text(a, al, b, bl),
        (Bytes { len: a }, Bytes { len: b }) => {
            let len = scalar::intersect_lens(a, b);
            Ok((!scalar::len_is_empty(&len))
                .then(|| vec![Bytes { len }])
                .unwrap_or_default())
        }
        (List { item: ai, len: al }, List { item: bi, len: bl }) => {
            let item = ai.meet(bi)?;
            let len = scalar::intersect_lens(al, bl);
            Ok((!scalar::len_is_empty(&len))
                .then(|| {
                    vec![List {
                        item: Box::new(item),
                        len,
                    }]
                })
                .unwrap_or_default())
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
        ) => {
            let key = ak.meet(bk)?;
            let value = av.meet(bv)?;
            let len = scalar::intersect_lens(al, bl);
            Ok((!scalar::len_is_empty(&len))
                .then(|| {
                    vec![Dict {
                        key: Box::new(key),
                        value: Box::new(value),
                        len,
                    }]
                })
                .unwrap_or_default())
        }
        (Dict { key, value, len }, Record(record)) | (Record(record), Dict { key, value, len }) => {
            apply_dict(record, key, value, len).map(|alt| alt.into_iter().collect())
        }
        (Tuple(a), Tuple(b)) if a.len() == b.len() => {
            let mut items = Vec::with_capacity(a.len());
            for (a, b) in a.iter().zip(b) {
                let item = a.meet(b)?;
                if item.alts.is_empty() {
                    return Ok(Vec::new());
                }
                items.push(item);
            }
            Ok(vec![Tuple(items)])
        }
        (Record(a), Record(b)) => meet_records(a, b).map(|alt| alt.into_iter().collect()),
        (Option(a), Option(b)) => Ok(vec![Option(Box::new(a.meet(b)?))]),
        (Result(aok, aerr), Result(bok, berr)) => {
            let ok = aok.meet(bok)?;
            let error = aerr.meet(berr)?;
            Ok((!ok.alts.is_empty() || !error.alts.is_empty())
                .then(|| vec![Result(Box::new(ok), Box::new(error))])
                .unwrap_or_default())
        }
        (Variant(a), Variant(b)) => {
            let mut variants = Vec::new();
            for (name, payload) in a {
                if let Some((_, other)) = b.iter().find(|(other, _)| other == name) {
                    let payload = payload.meet(other)?;
                    if !payload.alts.is_empty() {
                        variants.push((name.clone(), payload));
                    }
                }
            }
            Ok((!variants.is_empty())
                .then_some(vec![Variant(variants)])
                .unwrap_or_default())
        }
        _ => Ok(Vec::new()),
    }
}

fn merge_siblings(a: &[Sibling], b: &[Sibling]) -> Vec<Sibling> {
    let mut result = a.to_vec();
    for sibling in b {
        if !result.contains(sibling) {
            result.push(sibling.clone());
        }
    }
    result.sort_by(|a, b| (&a.field, a.op).cmp(&(&b.field, b.op)));
    result
}

fn apply_constraints(alt: &Alt, constraints: &[Constraint]) -> Phase<Option<Alt>> {
    let mut result = alt.clone();
    for constraint in constraints {
        let next = match constraint {
            Constraint::Len(op, value) => apply_len(&result, *op, *value)?,
            Constraint::Pattern { negated, text } => apply_pattern(&result, *negated, text)?,
            Constraint::Bound(bound) => apply_bound(&result, bound)?,
        };
        let Some(next) = next else { return Ok(None) };
        result = next;
    }
    Ok(Some(result))
}

fn apply_len(alt: &Alt, op: RelOp, value: u64) -> Phase<Option<Alt>> {
    let bound = scalar::normalize_lens(scalar::len_bounds(op, value), true);
    let mut result = alt.clone();
    let len = match &mut result {
        Alt::Str { len, .. }
        | Alt::Bytes { len }
        | Alt::List { len, .. }
        | Alt::Dict { len, .. } => len,
        Alt::Record(record) => &mut record.len,
        Alt::Pending(_) => return Ok(Some(result)),
        _ => return Err(super::type_error(super::no_span(), "length bound")),
    };
    *len = scalar::intersect_lens(len, &bound);
    if scalar::len_is_empty(len) {
        return Ok(None);
    }
    if let Alt::Record(record) = &mut result {
        if !record.open && !record_lengths_possible(record) {
            return Ok(None);
        }
        record.len_written = true;
    }
    Ok(Some(result))
}

fn apply_pattern(alt: &Alt, negated: bool, pattern: &str) -> Phase<Option<Alt>> {
    let Alt::Str { text, len } = alt else {
        return Err(super::type_error(super::no_span(), "text pattern"));
    };
    // Parse now so malformed patterns are E_PATTERN even if another constraint is bottom.
    PatternLang::parse(pattern).map_err(|error| error.finding(super::no_span(), "text pattern"))?;
    let mut result = alt.clone();
    let Alt::Str { text: output, .. } = &mut result else {
        return Ok(None);
    };
    *output = match text {
        Text::Any | Text::Constrained { .. } => {
            let mut constrained = match text {
                Text::Constrained {
                    matches,
                    excludes,
                    order,
                    not_literals,
                } => Text::Constrained {
                    matches: matches.clone(),
                    excludes: excludes.clone(),
                    order: order.clone(),
                    not_literals: not_literals.clone(),
                },
                _ => Text::Constrained {
                    matches: vec![],
                    excludes: vec![],
                    order: vec![],
                    not_literals: vec![],
                },
            };
            let Text::Constrained {
                matches, excludes, ..
            } = &mut constrained
            else {
                unreachable!()
            };
            if negated {
                excludes.push(pattern.to_owned())
            } else {
                matches.push(pattern.to_owned())
            };
            constrained
        }
        Text::Literal(literal) => {
            let matches = PatternLang::parse(pattern)
                .map_err(|error| error.finding(super::no_span(), "text pattern"))?;
            let contained = matches
                .contains(literal)
                .map_err(|error| error.finding(super::no_span(), "text pattern"))?;
            let accepted = if negated { !contained } else { contained };
            if !accepted || !len.contains(literal.len() as u64) {
                return Ok(None);
            }
            Text::Literal(literal.clone())
        }
    };
    if let Text::Constrained { .. } = output {
        let compiled = language::<PatternLang>(output, len)
            .map_err(|error| error.finding(super::no_span(), "text pattern"))?;
        if compiled
            .is_empty()
            .map_err(|error| error.finding(super::no_span(), "text pattern"))?
        {
            return Ok(None);
        }
    }
    Ok(Some(result))
}

fn apply_bound(alt: &Alt, bound: &Bound) -> Phase<Option<Alt>> {
    let mut result = alt.clone();
    match (&mut result, bound) {
        (
            Alt::Int {
                ranges,
                siblings: _,
                lo_written,
                hi_written,
            },
            Bound::Int(op, value),
        ) => {
            *ranges = if *op == RelOp::Ne {
                scalar::remove_point(ranges, *value)
            } else {
                scalar::intersect_ranges(ranges, &scalar::int_range(*op, *value))
            };
            *lo_written |= writes_lower(*op);
            *hi_written |= writes_upper(*op);
        }
        (Alt::Int { siblings, .. } | Alt::Instant { siblings, .. }, Bound::Sibling(op, field)) => {
            siblings.push(Sibling {
                op: *op,
                field: field.clone(),
            });
            siblings.sort_by(|a, b| (&a.field, a.op).cmp(&(&b.field, b.op)));
            siblings.dedup();
            return Ok(Some(result));
        }
        (Alt::Instant { ranges, .. }, Bound::Int(op, value)) => {
            *ranges = if *op == RelOp::Ne {
                scalar::remove_point(ranges, *value)
            } else {
                scalar::intersect_ranges(ranges, &scalar::instant_range(*op, *value))
            };
        }
        (Alt::Instant { ranges, .. }, Bound::Text(op, value)) => {
            let instant = scalar::parse_instant(value)
                .ok_or_else(|| super::type_error(super::no_span(), "instant bound"))?;
            *ranges = if *op == RelOp::Ne {
                scalar::remove_point(ranges, instant)
            } else {
                scalar::intersect_ranges(ranges, &scalar::instant_range(*op, instant))
            };
        }
        (
            Alt::Float {
                ranges,
                lo_written,
                hi_written,
            },
            Bound::Float(op, value),
        ) => {
            *ranges = if *op == RelOp::Ne {
                scalar::remove_float_point(ranges, *value)
            } else {
                scalar::intersect_floats(ranges, &scalar::float_range(*op, *value))
            };
            *lo_written |= writes_lower(*op);
            *hi_written |= writes_upper(*op);
        }
        (Alt::Str { text, len }, Bound::Text(op, value)) => {
            if let Text::Literal(literal) = text {
                let accepted = compare_text(*op, literal, value);
                if !accepted || !len.contains(literal.len() as u64) {
                    return Ok(None);
                }
                return Ok(Some(result));
            }
            if let Alt::Str { text, .. } = &mut result {
                *text = match text {
                    Text::Any => Text::Constrained {
                        matches: vec![],
                        excludes: vec![],
                        order: if *op == RelOp::Ne {
                            vec![]
                        } else {
                            vec![(*op, value.clone())]
                        },
                        not_literals: if *op == RelOp::Ne {
                            vec![value.clone()]
                        } else {
                            vec![]
                        },
                    },
                    Text::Constrained {
                        matches,
                        excludes,
                        order,
                        not_literals,
                    } => {
                        if *op == RelOp::Ne {
                            not_literals.push(value.clone())
                        } else {
                            order.push((*op, value.clone()))
                        };
                        Text::Constrained {
                            matches: std::mem::take(matches),
                            excludes: std::mem::take(excludes),
                            order: std::mem::take(order),
                            not_literals: std::mem::take(not_literals),
                        }
                    }
                    Text::Literal(_) => unreachable!(),
                };
            }
        }
        _ => return Err(super::type_error(super::no_span(), "scalar bound")),
    }
    let empty = match &result {
        Alt::Int { ranges, .. } | Alt::Instant { ranges, .. } => ranges.is_empty(),
        Alt::Float { ranges, .. } => ranges.is_empty(),
        Alt::Str { text, len } => {
            if !matches!(text, Text::Literal(_)) {
                language::<PatternLang>(text, len)
                    .and_then(|language| language.is_empty())
                    .map_err(|error| error.finding(super::no_span(), "text bound"))?
            } else {
                false
            }
        }
        _ => false,
    };
    Ok((!empty).then_some(result))
}

fn compare_text(op: RelOp, left: &str, right: &str) -> bool {
    let ordering = left.cmp(right);
    match op {
        RelOp::Eq => ordering.is_eq(),
        RelOp::Ne => !ordering.is_eq(),
        RelOp::Lt => ordering.is_lt(),
        RelOp::Le => ordering.is_le(),
        RelOp::Gt => ordering.is_gt(),
        RelOp::Ge => ordering.is_ge(),
    }
}

fn writes_lower(op: RelOp) -> bool {
    matches!(op, RelOp::Eq | RelOp::Ge | RelOp::Gt)
}

fn writes_upper(op: RelOp) -> bool {
    matches!(op, RelOp::Eq | RelOp::Le | RelOp::Lt)
}

fn meet_text(a: &Text, alen: &Len, b: &Text, blen: &Len) -> Phase<Vec<Alt>> {
    let len = scalar::intersect_lens(alen, blen);
    if scalar::len_is_empty(&len) {
        return Ok(Vec::new());
    }
    match (a, b) {
        (Text::Literal(literal), _) | (_, Text::Literal(literal)) => {
            let other = if matches!(a, Text::Literal(_)) {
                (b, blen)
            } else {
                (a, alen)
            };
            let accepted = language::<PatternLang>(other.0, other.1)
                .and_then(|language| language.contains(literal))
                .map_err(|error| error.finding(super::no_span(), "text meet"))?;
            if accepted && len.contains(literal.len() as u64) {
                Ok(vec![Alt::Str {
                    text: Text::Literal(literal.clone()),
                    len,
                }])
            } else {
                Ok(Vec::new())
            }
        }
        (Text::Any, other) | (other, Text::Any) => Ok(vec![Alt::Str {
            text: other.clone(),
            len,
        }]),
        (
            Text::Constrained {
                matches: am,
                excludes: ae,
                order: ao,
                not_literals: an,
            },
            Text::Constrained {
                matches: bm,
                excludes: be,
                order: bo,
                not_literals: bn,
            },
        ) => {
            let text = Text::Constrained {
                matches: merge_strings(am, bm),
                excludes: merge_strings(ae, be),
                order: merge_orders(ao, bo),
                not_literals: merge_strings(an, bn),
            };
            let empty = language::<PatternLang>(&text, &len)
                .and_then(|language| language.is_empty())
                .map_err(|error| error.finding(super::no_span(), "text meet"))?;
            Ok((!empty)
                .then_some(vec![Alt::Str { text, len }])
                .unwrap_or_default())
        }
    }
}

fn merge_strings(a: &[String], b: &[String]) -> Vec<String> {
    let mut result = a.to_vec();
    result.extend(b.iter().filter(|value| !a.contains(value)).cloned());
    result.sort();
    result.dedup();
    result
}

fn merge_orders(a: &[(RelOp, String)], b: &[(RelOp, String)]) -> Vec<(RelOp, String)> {
    let mut result = a.to_vec();
    result.extend(b.iter().filter(|value| !a.contains(value)).cloned());
    result.sort();
    result.dedup();
    result
}

fn apply_dict(record: &Record, key: &Ty, value: &Ty, len: &Len) -> Phase<Option<Alt>> {
    let mut result = record.clone();
    result.len = scalar::intersect_lens(&result.len, len);
    if scalar::len_is_empty(&result.len) {
        return Ok(None);
    }
    let names: Vec<String> = result.fields.keys().cloned().collect();
    for name in names {
        let key_type = Ty::one(Alt::Str {
            text: Text::Literal(name.clone()),
            len: Len::exact(name.len() as u64),
        });
        if !key_type.is_subset(key)? {
            let remove = result
                .fields
                .get(&name)
                .is_some_and(|field| field.presence == Presence::Optional);
            if remove {
                result.fields.remove(&name);
                continue;
            }
            return Ok(None);
        }
        let field = result
            .fields
            .get(&name)
            .cloned()
            .ok_or_else(|| super::unproved(super::no_span(), "record field"))?;
        let ty = field.ty.meet(value)?;
        if ty.alts.is_empty() && field.presence != Presence::Optional {
            return Ok(None);
        }
        if let Some(output) = result.fields.get_mut(&name) {
            output.ty = ty;
        }
    }
    if result.open {
        let rest = match result.rest.take() {
            Some(old) => RecordRest {
                key: old.key.meet(key)?,
                value: old.value.meet(value)?,
            },
            None => RecordRest {
                key: key.clone(),
                value: value.clone(),
            },
        };
        result.rest = Some(Box::new(rest));
    }
    if !result.open && !record_lengths_possible(&result) {
        return Ok(None);
    }
    Ok(Some(Alt::Record(result)))
}

fn meet_records(a: &Record, b: &Record) -> Phase<Option<Alt>> {
    let open = a.open && b.open;
    let mut result = Record {
        fields: std::collections::BTreeMap::new(),
        open,
        len: scalar::intersect_lens(&a.len, &b.len),
        len_written: a.len_written || b.len_written,
        rest: None,
    };
    let names: BTreeSet<String> = a.fields.keys().chain(b.fields.keys()).cloned().collect();
    for name in names {
        match (a.fields.get(&name), b.fields.get(&name)) {
            (Some(left), Some(right)) => {
                if left.wire != right.wire {
                    return Ok(None);
                }
                let ty = left.ty.meet(&right.ty)?;
                let presence = meet_presence(left.presence, right.presence);
                if ty.alts.is_empty() && presence != Presence::Optional {
                    return Ok(None);
                }
                result.fields.insert(
                    name,
                    Field {
                        presence,
                        wire: left.wire.clone(),
                        ty,
                    },
                );
            }
            (Some(field), None) | (None, Some(field)) => {
                let other_open = if a.fields.contains_key(&name) {
                    b.open
                } else {
                    a.open
                };
                if !other_open {
                    if field.presence != Presence::Optional {
                        return Ok(None);
                    }
                    continue;
                }
                result.fields.insert(name, field.clone());
            }
            (None, None) => unreachable!("field name comes from one record"),
        }
    }
    result.rest = match (&a.rest, &b.rest) {
        (Some(a), Some(b)) => Some(Box::new(RecordRest {
            key: a.key.meet(&b.key)?,
            value: a.value.meet(&b.value)?,
        })),
        (Some(rest), None) | (None, Some(rest)) if open => Some(rest.clone()),
        _ => None,
    };
    if !open && !record_lengths_possible(&result) {
        return Ok(None);
    }
    Ok(Some(Alt::Record(result)))
}

fn meet_presence(a: Presence, b: Presence) -> Presence {
    match (a, b) {
        (Presence::Supplied, _) | (_, Presence::Supplied) => Presence::Supplied,
        (Presence::Plain, _) | (_, Presence::Plain) => Presence::Plain,
        _ => Presence::Optional,
    }
}

fn record_lengths_possible(record: &Record) -> bool {
    let required = record
        .fields
        .values()
        .filter(|field| field.presence != Presence::Optional)
        .count() as u64;
    let total = record.fields.len() as u64;
    (required..=total).any(|count| record.len.contains(count))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::Value;

    #[test]
    fn integer_ne_splits_and_meet_is_commutative() {
        let all = Ty::int(i64::MIN, i64::MAX);
        let not_five = Ty::one(Alt::Pending(vec![Constraint::Bound(Bound::Int(
            RelOp::Ne,
            5,
        ))]));
        let result = all.meet(&not_five).unwrap();
        assert!(!result.contains(&Value::Int(5)));
        assert!(result.contains(&Value::Int(4)));
        assert!(result.contains(&Value::Int(6)));
        assert_eq!(result, not_five.meet(&all).unwrap());
    }

    #[test]
    fn defaults_follow_meet_and_join_rules() {
        let marked = Ty {
            alts: Ty::int(1, 1).alts,
            default: Some(Ty::int(1, 1).alts),
        };
        let plain = Ty::int(1, 2);
        let met = marked.meet(&plain).unwrap();
        assert_eq!(met.default_value(), Some(Value::Int(1)));
        let joined = marked.join(&plain).unwrap();
        assert_eq!(joined.default_value(), Some(Value::Int(1)));
    }

    #[test]
    fn closed_record_rejects_missing_required_field() {
        let field = |presence| {
            Ty::one(Alt::Record(Record {
                fields: std::collections::BTreeMap::from([(
                    "a".to_owned(),
                    Field {
                        presence,
                        wire: "a".to_owned(),
                        ty: Ty::int(0, 1),
                    },
                )]),
                open: false,
                len: Len::any(),
                len_written: false,
                rest: None,
            }))
        };
        assert!(
            field(Presence::Plain)
                .meet(&Ty::one(Alt::Record(Record {
                    fields: Default::default(),
                    open: false,
                    len: Len::any(),
                    len_written: false,
                    rest: None,
                })))
                .unwrap()
                .alts
                .is_empty()
        );
    }
}
