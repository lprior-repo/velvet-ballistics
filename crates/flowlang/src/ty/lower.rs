//! Lowering from the written AST to semantic types.
use std::collections::BTreeMap;

use crate::ast::{
    Alternative, BoundValue, Kind, Member, Presence, RelOp, Scalar, SizedInt, Type, TypeNode,
};
use crate::diag::{Code, Finding, Phase};

use super::scalar::{INT_HI, INT_LO};
use super::{Alt, Bound, Constraint, Field, FloatRange, Len, Range, Record, Text, Ty};

pub(crate) trait Declarations {
    fn named(&mut self, name: &crate::ast::Name, depth: usize) -> Phase<Ty>;
}

pub(crate) fn lower<D: Declarations>(decls: &mut D, ty: &Type) -> Phase<Ty> {
    lower_at(decls, ty, 0)
}

fn lower_at<D: Declarations>(decls: &mut D, ty: &Type, depth: usize) -> Phase<Ty> {
    if depth > super::MAX_DEPTH {
        return Err(vec![super::finding(
            Code::Size,
            ty.span,
            "type depth",
            "at most 16",
        )]);
    }
    match &ty.node {
        TypeNode::Bottom => Ok(Ty::bottom()),
        TypeNode::Top => Ok(Ty::top()),
        TypeNode::Kind(kind) => Ok(kind_type(*kind)),
        TypeNode::Sized(sized) => Ok(sized_type(*sized)),
        TypeNode::Literal(scalar) => literal(scalar, ty.span),
        TypeNode::Bound(op, value) => Ok(Ty::one(Alt::Pending(vec![Constraint::Bound(bound(
            *op, value, ty.span,
        )?)]))),
        TypeNode::Len(op, value) => Ok(Ty::one(Alt::Pending(vec![Constraint::Len(*op, *value)]))),
        TypeNode::Pattern { negated, text } => {
            Ok(Ty::one(Alt::Pending(vec![Constraint::Pattern {
                negated: *negated,
                text: text.clone(),
            }])))
        }
        TypeNode::Meet(terms) => {
            let mut result = Ty::top();
            for term in terms {
                let next = lower_at(decls, term, depth + 1)?;
                result = result.meet(&next)?;
            }
            Ok(result)
        }
        TypeNode::Join(alternatives) => lower_join(decls, alternatives, depth),
        TypeNode::Record { members, open } => lower_record(decls, members, *open, ty.span, depth),
        TypeNode::List(item) => Ok(Ty::one(Alt::List {
            item: Box::new(lower_at(decls, item, depth + 1)?),
            len: Len::any(),
        })),
        TypeNode::Dict(key, value) => Ok(Ty::one(Alt::Dict {
            key: Box::new(lower_at(decls, key, depth + 1)?),
            value: Box::new(lower_at(decls, value, depth + 1)?),
            len: Len::any(),
        })),
        TypeNode::Tuple(items) => {
            let mut result = Vec::new();
            for item in items {
                result.push(lower_at(decls, item, depth + 1)?);
            }
            Ok(Ty::one(Alt::Tuple(result)))
        }
        TypeNode::Option(item) => Ok(Ty::one(Alt::Option(Box::new(lower_at(
            decls,
            item,
            depth + 1,
        )?)))),
        TypeNode::Result(ok, error) => Ok(Ty::one(Alt::Result(
            Box::new(lower_at(decls, ok, depth + 1)?),
            Box::new(lower_at(decls, error, depth + 1)?),
        ))),
        TypeNode::Variant(variants) => {
            let mut result = Vec::new();
            let mut names = BTreeMap::new();
            for (name, payload) in variants {
                if names.insert(name.text.clone(), ()).is_some() {
                    return Err(vec![super::finding(
                        Code::Duplicate,
                        name.span,
                        "variant",
                        "unique alternatives",
                    )]);
                }
                result.push((name.text.clone(), lower_at(decls, payload, depth + 1)?));
            }
            Ok(Ty::one(Alt::Variant(result)))
        }
        TypeNode::Named(name) => decls.named(name, depth + 1),
    }
}

fn lower_join<D: Declarations>(
    decls: &mut D,
    alternatives: &[Alternative],
    depth: usize,
) -> Phase<Ty> {
    let marked = alternatives
        .iter()
        .filter(|alternative| alternative.default)
        .count();
    if marked > 1 {
        let span = alternatives
            .iter()
            .find(|alternative| alternative.default)
            .map_or(super::no_span(), |alternative| alternative.ty.span);
        return Err(vec![super::finding(
            Code::Default,
            span,
            "join default",
            "at most one marked alternative",
        )]);
    }
    let mut result = Ty::bottom();
    for alternative in alternatives {
        let mut next = lower_at(decls, &alternative.ty, depth + 1)?;
        if marked == 1 {
            if alternative.default {
                if next.default.is_none() {
                    next.default = Some(next.alts.clone());
                }
            } else {
                next.default = None;
            }
        }
        result = result.join(&next)?;
    }
    Ok(result)
}

fn lower_record<D: Declarations>(
    decls: &mut D,
    members: &[Member],
    open: bool,
    span: crate::ast::Span,
    depth: usize,
) -> Phase<Ty> {
    let mut result = Ty::top();
    for member in members {
        match member {
            Member::Embed(name) => {
                let embedded = decls.named(name, depth + 1)?;
                let mut opened = embedded;
                for alt in &mut opened.alts {
                    let Alt::Record(record) = alt else {
                        return Err(super::type_error(name.span, "embedded type"));
                    };
                    record.open = true;
                }
                result = result.meet(&opened)?;
            }
            Member::Field { .. } => {}
        }
    }
    let mut fields = BTreeMap::new();
    let mut wires = BTreeMap::new();
    for member in members {
        let Member::Field {
            name,
            presence,
            wire,
            ty,
        } = member
        else {
            continue;
        };
        let wire = wire.clone().unwrap_or_else(|| name.text.clone());
        if let Some(previous) = wires.insert(wire.clone(), name.span) {
            return Err(vec![
                super::finding(
                    Code::Duplicate,
                    previous,
                    "record wire name",
                    "unique wire names",
                ),
                super::finding(
                    Code::Duplicate,
                    name.span,
                    "record wire name",
                    "unique wire names",
                ),
            ]);
        }
        let field = Field {
            presence: *presence,
            wire,
            ty: lower_at(decls, ty, depth + 1)?,
        };
        fields.insert(name.text.clone(), field);
    }
    let explicit = Ty::one(Alt::Record(Record {
        fields,
        open,
        len: Len::any(),
        len_written: false,
        rest: None,
    }));
    let combined = result.meet(&explicit)?;
    if combined.alts.is_empty() && open {
        Err(vec![super::finding(
            Code::Bottom,
            span,
            "record meet",
            "a non-bottom record",
        )])
    } else {
        Ok(combined)
    }
}

fn bound(op: RelOp, value: &BoundValue, span: crate::ast::Span) -> Phase<Bound> {
    match value {
        BoundValue::Sibling(name) => Ok(Bound::Sibling(op, name.text.clone())),
        BoundValue::Scalar(Scalar::Int(value)) => Ok(Bound::Int(op, *value)),
        BoundValue::Scalar(Scalar::Decimal(text)) => text
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .map(|value| Bound::Float(op, value))
            .ok_or_else(|| super::type_error(span, "decimal bound")),
        BoundValue::Scalar(Scalar::Text(text)) => Ok(Bound::Text(op, text.clone())),
        BoundValue::Scalar(Scalar::Bool(_)) => Err(super::type_error(span, "scalar bound")),
    }
}

fn literal(scalar: &Scalar, span: crate::ast::Span) -> Phase<Ty> {
    match scalar {
        Scalar::Int(value) => Ok(Ty::int(*value, *value)),
        Scalar::Decimal(text) => {
            let value = text
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite())
                .ok_or_else(|| super::type_error(span, "finite decimal"))?;
            Ok(Ty::one(Alt::Float {
                ranges: vec![FloatRange {
                    lo: value,
                    hi: value,
                    lo_open: false,
                    hi_open: false,
                }],
                lo_written: true,
                hi_written: true,
            }))
        }
        Scalar::Text(text) => Ok(Ty::one(Alt::Str {
            text: Text::Literal(text.clone()),
            len: Len::exact(text.len().try_into().unwrap_or(u64::MAX)),
        })),
        Scalar::Bool(value) => Ok(Ty::one(Alt::Bool(Some(*value)))),
    }
}

fn kind_type(kind: Kind) -> Ty {
    match kind {
        Kind::Bool => Ty::one(Alt::Bool(None)),
        Kind::Int => Ty::one(Alt::Int {
            ranges: vec![Range {
                lo: INT_LO,
                hi: INT_HI,
            }],
            siblings: Vec::new(),
            lo_written: false,
            hi_written: false,
        }),
        Kind::Float => Ty::one(Alt::Float {
            ranges: vec![FloatRange {
                lo: f64::NEG_INFINITY,
                hi: f64::INFINITY,
                lo_open: false,
                hi_open: false,
            }],
            lo_written: false,
            hi_written: false,
        }),
        Kind::String => Ty::string(),
        Kind::Bytes => Ty::one(Alt::Bytes { len: Len::any() }),
        Kind::Instant => Ty::one(Alt::Instant {
            ranges: vec![Range {
                lo: super::scalar::INSTANT_LO,
                hi: super::scalar::INSTANT_HI,
            }],
            siblings: Vec::new(),
        }),
        Kind::Null => Ty::one(Alt::Null),
        Kind::Unit => Ty::one(Alt::Unit),
    }
}

fn sized_type(sized: SizedInt) -> Ty {
    let (lo, hi) = match sized {
        SizedInt::Int8 => (-128, 127),
        SizedInt::Int16 => (-32_768, 32_767),
        SizedInt::Int32 => (-2_147_483_648, 2_147_483_647),
        SizedInt::Int64 => (INT_LO, INT_HI),
        SizedInt::Uint8 => (0, 255),
        SizedInt::Uint16 => (0, 65_535),
        SizedInt::Uint32 => (0, 4_294_967_295),
        SizedInt::Rune => (0, 1_114_111),
    };
    Ty::int(lo, hi)
}

pub(crate) fn validate_siblings(ty: &Ty) -> Phase<()> {
    let mut findings = Vec::new();
    for alt in &ty.alts {
        validate_alt(alt, &mut findings);
    }
    if findings.is_empty() {
        Ok(())
    } else {
        Err(findings)
    }
}

fn validate_alt(alt: &Alt, findings: &mut Vec<Finding>) {
    match alt {
        Alt::Record(record) => {
            for field in record.fields.values() {
                validate_sibling_fields(field, record, findings);
                validate_alt_ty(&field.ty, findings);
            }
        }
        Alt::List { item, .. } | Alt::Option(item) => validate_alt_ty(item, findings),
        Alt::Dict { key, value, .. } | Alt::Result(key, value) => {
            validate_alt_ty(key, findings);
            validate_alt_ty(value, findings);
        }
        Alt::Tuple(items) => {
            for item in items {
                validate_alt_ty(item, findings);
            }
        }
        Alt::Variant(variants) => {
            for (_, payload) in variants {
                validate_alt_ty(payload, findings);
            }
        }
        _ => {}
    }
}

fn validate_alt_ty(ty: &Ty, findings: &mut Vec<Finding>) {
    for alt in &ty.alts {
        validate_alt(alt, findings);
    }
}

fn validate_sibling_fields(field: &Field, record: &Record, findings: &mut Vec<Finding>) {
    for alt in &field.ty.alts {
        let siblings: &[super::Sibling] = match alt {
            Alt::Int { siblings, .. } | Alt::Instant { siblings, .. } => siblings,
            _ => &[],
        };
        for sibling in siblings {
            let Some(other) = record.fields.get(&sibling.field) else {
                findings.push(super::finding(
                    Code::Unknown,
                    super::no_span(),
                    "sibling bound",
                    "a declared sibling",
                ));
                continue;
            };
            if field.presence == Presence::Optional || other.presence == Presence::Optional {
                findings.extend(super::type_error(super::no_span(), "sibling presence"));
            }
            let same_kind = matches!(
                (alt, single_alt(&other.ty)),
                (Alt::Int { .. }, Some(Alt::Int { .. }))
                    | (Alt::Instant { .. }, Some(Alt::Instant { .. }))
            );
            if !same_kind {
                findings.extend(super::type_error(super::no_span(), "sibling kind"));
            }
        }
    }
}

fn single_alt(ty: &Ty) -> Option<&Alt> {
    if ty.alts.len() == 1 {
        ty.alts.first()
    } else {
        None
    }
}
