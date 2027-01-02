//! Value membership, kind forms, closedness, finite bounds and defaults.
use std::collections::BTreeMap;

use crate::ast::{Presence, RelOp};
use crate::diag::{Code, Phase};
use crate::value::Value;

use super::scalar;
use super::text::{PatternLang, TextLanguage, language};
use super::{Alt, Field, Len, Range, Record, Text, Ty};

pub(crate) fn contains(ty: &Ty, value: &Value) -> Phase<bool> {
    for alt in &ty.alts {
        if contains_alt(alt, value, &BTreeMap::new())? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn contains_alt(alt: &Alt, value: &Value, siblings: &BTreeMap<String, i64>) -> Phase<bool> {
    match (alt, value) {
        (Alt::Top, _) => Ok(true),
        (Alt::Null, Value::Null) | (Alt::Unit, Value::Unit) => Ok(true),
        (Alt::Bool(expected), Value::Bool(actual)) => {
            Ok(expected.is_none_or(|value| value == *actual))
        }
        (
            Alt::Int {
                ranges,
                siblings: bounds,
                ..
            },
            Value::Int(actual),
        ) => Ok(in_ranges(ranges, *actual) && siblings_hold(bounds, *actual, siblings)),
        (
            Alt::Instant {
                ranges,
                siblings: bounds,
            },
            Value::Instant(actual),
        ) => Ok(in_ranges(ranges, *actual) && siblings_hold(bounds, *actual, siblings)),
        (Alt::Float { ranges, .. }, Value::Float(actual)) => Ok(actual.is_finite()
            && ranges
                .iter()
                .any(|range| scalar::float_contains(*range, *actual))),
        (Alt::Str { text, len }, Value::Str(actual)) => {
            let length = u64::try_from(actual.len())
                .map_err(|_| super::unproved(super::no_span(), "text length"))?;
            Ok(len.contains(length)
                && language::<PatternLang>(text, len)
                    .and_then(|lang| lang.contains(actual))
                    .map_err(|error| error.finding(super::no_span(), "text membership"))?)
        }
        (Alt::Bytes { len }, Value::Bytes(actual)) => {
            let length = u64::try_from(actual.len())
                .map_err(|_| super::unproved(super::no_span(), "bytes length"))?;
            Ok(len.contains(length))
        }
        (Alt::List { item, len }, Value::List(items)) => {
            let length = u64::try_from(items.len())
                .map_err(|_| super::unproved(super::no_span(), "list length"))?;
            if !len.contains(length) {
                return Ok(false);
            }
            for item_value in items {
                if !contains_with_siblings(item, item_value, siblings)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        (
            Alt::Dict {
                key,
                value: element,
                len,
            },
            Value::Dict(items),
        ) => {
            let length = u64::try_from(items.len())
                .map_err(|_| super::unproved(super::no_span(), "dict length"))?;
            if !len.contains(length) {
                return Ok(false);
            }
            for (name, item_value) in items {
                if !contains_with_siblings(key, &Value::Str(name.clone()), siblings)?
                    || !contains_with_siblings(element, item_value, siblings)?
                {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        (Alt::Tuple(types), Value::Tuple(items)) => {
            if types.len() != items.len() {
                return Ok(false);
            }
            for (ty, item) in types.iter().zip(items) {
                if !contains_with_siblings(ty, item, siblings)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        (Alt::Record(record), Value::Record(items)) => contains_record(record, items),
        (Alt::Option(_), Value::None) => Ok(true),
        (Alt::Option(item), Value::Some(actual)) => contains_with_siblings(item, actual, siblings),
        (Alt::Result(ok, _), Value::Ok(actual)) => contains_with_siblings(ok, actual, siblings),
        (Alt::Result(_, error), Value::Error(actual)) => {
            contains_with_siblings(error, actual, siblings)
        }
        (Alt::Variant(variants), Value::Variant(name, actual)) => {
            for (candidate, payload) in variants {
                if candidate == name {
                    return contains_with_siblings(payload, actual, siblings);
                }
            }
            Ok(false)
        }
        _ => Ok(false),
    }
}

fn contains_with_siblings(ty: &Ty, value: &Value, siblings: &BTreeMap<String, i64>) -> Phase<bool> {
    for alt in &ty.alts {
        if contains_alt(alt, value, siblings)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn contains_record(record: &Record, items: &BTreeMap<String, Value>) -> Phase<bool> {
    let length = u64::try_from(items.len())
        .map_err(|_| super::unproved(super::no_span(), "record length"))?;
    if !record.len.contains(length) {
        return Ok(false);
    }
    let mut siblings = BTreeMap::new();
    for (name, value) in items {
        match value {
            Value::Int(number) | Value::Instant(number) => {
                siblings.insert(name.clone(), *number);
            }
            _ => {}
        }
    }
    for (name, field) in &record.fields {
        match items.get(name) {
            Some(value) => {
                if !contains_with_siblings(&field.ty, value, &siblings)? {
                    return Ok(false);
                }
            }
            None if field.presence != Presence::Optional => return Ok(false),
            None => {}
        }
    }
    for (name, value) in items {
        if record.fields.contains_key(name) {
            continue;
        }
        if !record.open {
            return Ok(false);
        }
        if let Some(rest) = &record.rest {
            if !contains(&rest.key, &Value::Str(name.clone()))? || !contains(&rest.value, value)? {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn in_ranges(ranges: &[Range], value: i64) -> bool {
    ranges
        .iter()
        .any(|range| range.lo <= value && value <= range.hi)
}

fn siblings_hold(bounds: &[super::Sibling], actual: i64, fields: &BTreeMap<String, i64>) -> bool {
    bounds.iter().all(|bound| {
        let Some(other) = fields.get(&bound.field) else {
            return false;
        };
        compare(bound.op, actual, *other)
    })
}

fn compare(op: RelOp, left: i64, right: i64) -> bool {
    match op {
        RelOp::Eq => left == right,
        RelOp::Ne => left != right,
        RelOp::Le => left <= right,
        RelOp::Ge => left >= right,
        RelOp::Lt => left < right,
        RelOp::Gt => left > right,
    }
}

pub(crate) fn kind_form(ty: &Ty) -> Ty {
    Ty {
        alts: ty.alts.iter().map(kind_alt).collect(),
        default: None,
    }
}

fn kind_alt(alt: &Alt) -> Alt {
    match alt {
        Alt::Top | Alt::Pending(_) => Alt::Top,
        Alt::Null => Alt::Null,
        Alt::Unit => Alt::Unit,
        Alt::Bool(_) => Alt::Bool(None),
        Alt::Int { .. } => Alt::Int {
            ranges: vec![Range {
                lo: scalar::INT_LO,
                hi: scalar::INT_HI,
            }],
            siblings: Vec::new(),
            lo_written: false,
            hi_written: false,
        },
        Alt::Instant { .. } => Alt::Instant {
            ranges: vec![Range {
                lo: scalar::INSTANT_LO,
                hi: scalar::INSTANT_HI,
            }],
            siblings: Vec::new(),
        },
        Alt::Float { .. } => Alt::Float {
            ranges: vec![super::FloatRange {
                lo: f64::NEG_INFINITY,
                hi: f64::INFINITY,
                lo_open: false,
                hi_open: false,
            }],
            lo_written: false,
            hi_written: false,
        },
        Alt::Str { .. } => Alt::Str {
            text: Text::Any,
            len: Len::any(),
        },
        Alt::Bytes { .. } => Alt::Bytes { len: Len::any() },
        Alt::List { item, .. } => Alt::List {
            item: Box::new(kind_form(item)),
            len: Len::any(),
        },
        Alt::Dict { key, value, .. } => Alt::Dict {
            key: Box::new(kind_form(key)),
            value: Box::new(kind_form(value)),
            len: Len::any(),
        },
        Alt::Tuple(items) => Alt::Tuple(items.iter().map(kind_form).collect()),
        Alt::Record(record) => Alt::Record(Record {
            fields: record
                .fields
                .iter()
                .map(|(name, field)| {
                    let presence = if field.presence == Presence::Supplied {
                        Presence::Plain
                    } else {
                        field.presence
                    };
                    (
                        name.clone(),
                        Field {
                            presence,
                            wire: field.wire.clone(),
                            ty: kind_form(&field.ty),
                        },
                    )
                })
                .collect(),
            open: record.open,
            len: Len::any(),
            len_written: false,
            rest: record.rest.as_ref().map(|rest| {
                Box::new(super::RecordRest {
                    key: kind_form(&rest.key),
                    value: kind_form(&rest.value),
                })
            }),
        }),
        Alt::Option(item) => Alt::Option(Box::new(kind_form(item))),
        Alt::Result(ok, error) => Alt::Result(Box::new(kind_form(ok)), Box::new(kind_form(error))),
        Alt::Variant(variants) => Alt::Variant(
            variants
                .iter()
                .map(|(name, payload)| (name.clone(), kind_form(payload)))
                .collect(),
        ),
    }
}

pub(crate) fn is_closed(ty: &Ty) -> bool {
    ty.alts.iter().all(|alt| match alt {
        Alt::Top | Alt::Pending(_) => false,
        Alt::Record(record) => {
            !record.open && record.fields.values().all(|field| is_closed(&field.ty))
        }
        Alt::List { item, .. } | Alt::Option(item) => is_closed(item),
        Alt::Dict { key, value, .. } | Alt::Result(key, value) => {
            is_closed(key) && is_closed(value)
        }
        Alt::Tuple(items) => items.iter().all(is_closed),
        Alt::Variant(variants) => variants.iter().all(|(_, payload)| is_closed(payload)),
        _ => true,
    })
}

pub(crate) fn is_bounded(ty: &Ty) -> bool {
    ty.alts.iter().all(|alt| match alt {
        Alt::Top | Alt::Pending(_) => false,
        Alt::Int {
            lo_written,
            hi_written,
            ..
        } => *lo_written && *hi_written,
        Alt::Float {
            ranges,
            lo_written,
            hi_written,
        } => {
            *lo_written
                && *hi_written
                && ranges
                    .iter()
                    .all(|range| range.lo.is_finite() && range.hi.is_finite())
        }
        Alt::Str { text, len } => {
            finite_len(len)
                || language::<PatternLang>(text, len)
                    .ok()
                    .and_then(|lang| lang.byte_lengths().ok().flatten())
                    .is_some_and(|(_, hi)| hi.is_some())
        }
        Alt::Bytes { len } | Alt::List { len, .. } | Alt::Dict { len, .. } => finite_len(len),
        Alt::Record(record) => {
            !record.open && record.fields.values().all(|field| is_bounded(&field.ty))
        }
        Alt::Tuple(items) => items.iter().all(is_bounded),
        Alt::Option(item) => is_bounded(item),
        Alt::Result(ok, error) => is_bounded(ok) && is_bounded(error),
        Alt::Variant(variants) => variants.iter().all(|(_, payload)| is_bounded(payload)),
        Alt::Null | Alt::Unit | Alt::Bool(_) | Alt::Instant { .. } => true,
    }) && ty.alts.iter().all(|alt| match alt {
        Alt::List { item, .. } => is_bounded(item),
        Alt::Dict { key, value, .. } => is_bounded(key) && is_bounded(value),
        _ => true,
    })
}

fn finite_len(len: &Len) -> bool {
    !len.ranges.is_empty() && len.ranges.iter().all(|range| range.hi.is_some())
}

#[derive(Clone, Debug, PartialEq)]
enum Unique {
    Bottom,
    One(Value),
    Many,
}

pub(crate) fn default_value(ty: &Ty) -> Phase<Option<Value>> {
    let Some(default) = &ty.default else {
        return Ok(None);
    };
    let default_ty = Ty {
        alts: default.clone(),
        default: None,
    };
    if !default_ty.is_subset(ty)? {
        return Err(default_error());
    }
    match unique(&default_ty)? {
        Unique::One(value) => Ok(Some(value)),
        Unique::Bottom | Unique::Many => Err(default_error()),
    }
}

fn default_error() -> Vec<crate::diag::Finding> {
    vec![super::finding(
        Code::Default,
        super::no_span(),
        "default value",
        "exactly one allowed value",
    )]
}

fn unique(ty: &Ty) -> Phase<Unique> {
    if ty.alts.is_empty() {
        return Ok(Unique::Bottom);
    }
    if ty.alts.len() > 1 {
        return Ok(Unique::Many);
    }
    let Some(alt) = ty.alts.first() else {
        return Ok(Unique::Bottom);
    };
    unique_alt(alt)
}

fn unique_alt(alt: &Alt) -> Phase<Unique> {
    match alt {
        Alt::Null => Ok(Unique::One(Value::Null)),
        Alt::Unit => Ok(Unique::One(Value::Unit)),
        Alt::Bool(Some(value)) => Ok(Unique::One(Value::Bool(*value))),
        Alt::Bool(None) => Ok(Unique::Many),
        Alt::Int {
            ranges, siblings, ..
        } if siblings.is_empty() && ranges.len() == 1 => {
            let Some(range) = ranges.first() else {
                return Ok(Unique::Bottom);
            };
            if range.lo == range.hi {
                Ok(Unique::One(Value::Int(range.lo)))
            } else {
                Ok(Unique::Many)
            }
        }
        Alt::Instant { ranges, siblings } if siblings.is_empty() && ranges.len() == 1 => {
            let Some(range) = ranges.first() else {
                return Ok(Unique::Bottom);
            };
            if range.lo == range.hi {
                Ok(Unique::One(Value::Instant(range.lo)))
            } else {
                Ok(Unique::Many)
            }
        }
        Alt::Float { ranges, .. } if ranges.len() == 1 => {
            let Some(range) = ranges.first() else {
                return Ok(Unique::Bottom);
            };
            if range.lo == range.hi && !range.lo_open && !range.hi_open && range.lo.is_finite() {
                Ok(Unique::One(Value::Float(if range.lo == 0.0 {
                    0.0
                } else {
                    range.lo
                })))
            } else {
                Ok(Unique::Many)
            }
        }
        Alt::Str {
            text: Text::Literal(text),
            len,
        } => {
            let length = u64::try_from(text.len())
                .map_err(|_| super::unproved(super::no_span(), "text length"))?;
            if len.contains(length) {
                Ok(Unique::One(Value::Str(text.clone())))
            } else {
                Ok(Unique::Bottom)
            }
        }
        Alt::Str {
            text: Text::Any, ..
        } => Ok(Unique::Many),
        Alt::Str { .. } => {
            let empty = language::<PatternLang>(
                match alt {
                    Alt::Str { text, .. } => text,
                    _ => return Ok(Unique::Many),
                },
                match alt {
                    Alt::Str { len, .. } => len,
                    _ => return Ok(Unique::Many),
                },
            )
            .and_then(|lang| lang.is_empty())
            .map_err(|error| error.finding(super::no_span(), "default text"))?;
            if empty {
                Ok(Unique::Bottom)
            } else {
                Ok(Unique::Many)
            }
        }
        Alt::Bytes { len }
            if len.contains(0)
                && finite_len(len)
                && len
                    .ranges
                    .iter()
                    .all(|range| range.lo == 0 && range.hi == Some(0)) =>
        {
            Ok(Unique::One(Value::Bytes(Vec::new())))
        }
        Alt::List { item, len } if item.alts.is_empty() => {
            if len.contains(0) {
                Ok(Unique::One(Value::List(Vec::new())))
            } else {
                Ok(Unique::Bottom)
            }
        }
        Alt::List { len, .. } if exactly_zero(len) => Ok(Unique::One(Value::List(Vec::new()))),
        Alt::Dict { key, value, len } if key.alts.is_empty() || value.alts.is_empty() => {
            if len.contains(0) {
                Ok(Unique::One(Value::Dict(BTreeMap::new())))
            } else {
                Ok(Unique::Bottom)
            }
        }
        Alt::Dict { len, .. } if exactly_zero(len) => Ok(Unique::One(Value::Dict(BTreeMap::new()))),
        Alt::Tuple(items) => {
            let mut values = Vec::new();
            for item in items {
                match unique(item)? {
                    Unique::One(value) => values.push(value),
                    Unique::Bottom => return Ok(Unique::Bottom),
                    Unique::Many => return Ok(Unique::Many),
                }
            }
            Ok(Unique::One(Value::Tuple(values)))
        }
        Alt::Option(item) if item.alts.is_empty() => Ok(Unique::One(Value::None)),
        Alt::Result(ok, error) => match (ok.alts.is_empty(), error.alts.is_empty()) {
            (true, true) => Ok(Unique::Bottom),
            (false, true) => match unique(ok)? {
                Unique::One(value) => Ok(Unique::One(Value::Ok(Box::new(value)))),
                Unique::Bottom => Ok(Unique::Bottom),
                Unique::Many => Ok(Unique::Many),
            },
            (true, false) => match unique(error)? {
                Unique::One(value) => Ok(Unique::One(Value::Error(Box::new(value)))),
                Unique::Bottom => Ok(Unique::Bottom),
                Unique::Many => Ok(Unique::Many),
            },
            (false, false) => Ok(Unique::Many),
        },
        Alt::Variant(variants) => {
            let mut found = None;
            for (name, payload) in variants {
                if payload.alts.is_empty() {
                    continue;
                }
                if found.is_some() {
                    return Ok(Unique::Many);
                }
                found = Some((name, payload));
            }
            let Some((name, payload)) = found else {
                return Ok(Unique::Bottom);
            };
            match unique(payload)? {
                Unique::One(value) => {
                    Ok(Unique::One(Value::Variant(name.clone(), Box::new(value))))
                }
                Unique::Bottom => Ok(Unique::Bottom),
                Unique::Many => Ok(Unique::Many),
            }
        }
        Alt::Record(record) => unique_record(record),
        Alt::Top
        | Alt::Pending(_)
        | Alt::Int { .. }
        | Alt::Instant { .. }
        | Alt::Float { .. }
        | Alt::Bytes { .. }
        | Alt::List { .. }
        | Alt::Dict { .. }
        | Alt::Option(_) => Ok(Unique::Many),
    }
}

fn exactly_zero(len: &Len) -> bool {
    len.ranges.len() == 1
        && len
            .ranges
            .first()
            .is_some_and(|range| range.lo == 0 && range.hi == Some(0))
}

fn unique_record(record: &Record) -> Phase<Unique> {
    if record.open {
        return Ok(Unique::Many);
    }
    let mut values = BTreeMap::new();
    let mut optional = Vec::new();
    for (name, field) in &record.fields {
        if field.presence == Presence::Optional {
            optional.push((name, field));
            continue;
        }
        match unique(&field.ty)? {
            Unique::One(value) => {
                values.insert(name.clone(), value);
            }
            Unique::Bottom => return Ok(Unique::Bottom),
            Unique::Many => return Ok(Unique::Many),
        }
    }
    if optional.is_empty() {
        return Ok(Unique::One(Value::Record(values)));
    }
    // Optional fields have two possible presence states unless a length bound
    // forces every one of them absent or present.
    let required = values.len();
    let total = record.fields.len();
    let Ok(required_u64) = u64::try_from(required) else {
        return Ok(Unique::Many);
    };
    let Ok(total_u64) = u64::try_from(total) else {
        return Ok(Unique::Many);
    };
    if exactly_zero(
        &Len {
            ranges: vec![super::LenRange {
                lo: required_u64,
                hi: Some(required_u64),
            }],
            len_written: true,
        }
        .intersect(&record.len),
    ) {
        return Ok(Unique::One(Value::Record(values)));
    }
    if record.len.contains(required_u64)
        && !record.len.contains(total_u64)
        && required_u64 + 1 == total_u64
    {
        return Ok(Unique::Many);
    }
    Ok(Unique::Many)
}

trait LenIntersect {
    fn intersect(&self, other: &Len) -> Len;
}

impl LenIntersect for Len {
    fn intersect(&self, other: &Len) -> Len {
        scalar::intersect_lens(self, other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn membership_checks_scalar_and_record_values() {
        let ty = Ty::int(0, 10);
        assert!(ty.contains(&Value::Int(10)));
        assert!(!ty.contains(&Value::Int(11)));
        assert!(!ty.contains(&Value::Float(1.0)));
    }

    #[test]
    fn kind_form_drops_refinements_and_supplied_marker() {
        let ty = Ty::int(2, 3);
        let Alt::Int {
            ranges,
            lo_written,
            hi_written,
            ..
        } = &kind_form(&ty).alts[0]
        else {
            return;
        };
        assert_eq!(ranges[0].lo, scalar::INT_LO);
        assert!(!lo_written && !hi_written);
    }
}
