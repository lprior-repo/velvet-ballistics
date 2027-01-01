//! What the host's types mean to the runtime.
use super::error::{Check, type_name, unsupported};
use vb_core::InputSlotKind as Kind;
use vb_core::workflow::{CompiledInputConstraint, CompiledInputField, ExtraFields, Presence};
use velvet_compiler::Ty;

/// Build a result from the leaves up, without recursion. `children` and `finish` see
/// each node once. `finish` gets the results of its children in order.
pub(super) fn fold<N: Clone, T, E>(
    root: N,
    mut children: impl FnMut(&N) -> Result<Vec<N>, E>,
    mut finish: impl FnMut(N, Vec<T>) -> Result<T, E>,
) -> Result<Option<T>, E> {
    let mut pending = vec![(root, None)];
    let mut built: Vec<T> = Vec::new();
    while let Some((node, base)) = pending.pop() {
        if let Some(base) = base {
            let parts = built.split_off(built.len().min(base));
            built.push(finish(node, parts)?);
            continue;
        }
        let inner = children(&node)?;
        pending.push((node, Some(built.len())));
        pending.extend(inner.into_iter().rev().map(|child| (child, None)));
    }
    Ok(built.pop())
}

pub(super) fn parts(ty: &Ty) -> Vec<&Ty> {
    match ty {
        Ty::List(_, _, item) | Ty::Option(item) => vec![item],
        Ty::Record(fields) | Ty::Variant(fields) => fields.values().collect(),
        Ty::Tuple(items) => items.iter().collect(),
        Ty::Result(ok, error) => vec![ok, error],
        Ty::Int(..)
        | Ty::Bool
        | Ty::Exact(_)
        | Ty::Float
        | Ty::Unit
        | Ty::Null
        | Ty::Text(..)
        | Ty::Bytes(..)
        | Ty::Instant(..)
        | Ty::Labels(_) => Vec::new(),
    }
}

/// Refuse a type that the value store or the JSON boundary cannot carry exactly.
pub(super) fn carried(root: &Ty, site: &str, input: bool) -> Check<()> {
    let mut pending = vec![root];
    while let Some(ty) = pending.pop() {
        let refused = match ty {
            Ty::Float => input,
            Ty::Bytes(..)
            | Ty::Instant(..)
            | Ty::Variant(_)
            | Ty::Tuple(_)
            | Ty::Option(_)
            | Ty::Result(..) => true,
            Ty::Int(..)
            | Ty::Bool
            | Ty::Exact(_)
            | Ty::Unit
            | Ty::Null
            | Ty::Text(..)
            | Ty::Labels(_)
            | Ty::List(..)
            | Ty::Record(_) => false,
        };
        if refused {
            return unsupported(site, format!("type `{}`", type_name(ty)));
        }
        pending.extend(parts(ty));
    }
    Ok(())
}

/// The most values that one value of this type adds to the store of a run.
pub(super) fn stored_values(root: &Ty) -> u64 {
    let counted = fold(
        root,
        |ty| Ok::<_, std::convert::Infallible>(parts(ty)),
        |ty, inner: Vec<u64>| {
            let inner = inner.into_iter().fold(0, u64::saturating_add);
            Ok(match ty {
                Ty::List(_, most, _) => {
                    let most = u64::try_from(*most).unwrap_or(0);
                    inner.saturating_mul(most).saturating_add(1)
                }
                Ty::Record(_) => inner.saturating_add(1),
                Ty::Text(..) | Ty::Labels(_) => 1,
                _ => 0,
            })
        },
    );
    match counted {
        Ok(Some(total)) => total,
        _ => 0,
    }
}

const fn kind(ty: &Ty) -> Kind {
    match ty {
        Ty::Int(..) | Ty::Instant(..) => Kind::I64,
        Ty::Bool | Ty::Exact(_) => Kind::Bool,
        Ty::Float => Kind::F64,
        Ty::Unit | Ty::Null => Kind::Null,
        Ty::Text(..) | Ty::Labels(_) => Kind::Symbol,
        Ty::Bytes(..) => Kind::Blob,
        Ty::List(..) | Ty::Tuple(_) => Kind::List,
        Ty::Record(_) | Ty::Variant(_) => Kind::Object,
        Ty::Option(_) | Ty::Result(..) => Kind::Any,
    }
}

/// The runtime's own check of the same type. It repeats the bounds that its schema
/// can express, so a recovered run refuses a changed input without this compiler.
pub(super) fn constraint(root: &Ty) -> Option<(Kind, CompiledInputConstraint)> {
    let built = fold(
        root,
        |ty| {
            let fields = matches!(ty, Ty::Record(_));
            Ok::<_, std::convert::Infallible>(if fields { parts(ty) } else { Vec::new() })
        },
        |ty, inner| Ok(bounds(ty, inner)),
    );
    let constraint = built.ok().flatten()?;
    Some((kind(root), constraint))
}

fn bounds(ty: &Ty, inner: Vec<CompiledInputConstraint>) -> CompiledInputConstraint {
    let mut out = CompiledInputConstraint::required();
    match ty {
        Ty::Int(low, high) => (out.min, out.max) = (Some(*low), Some(*high)),
        Ty::Text(low, high) => (out.min_length, out.max_length) = (Some(*low), Some(*high)),
        Ty::List(low, high, item) => {
            (out.min, out.max) = (Some(*low), Some(*high));
            out.element = Some(kind(item));
        }
        Ty::Record(fields) => {
            out.extra = ExtraFields::Reject;
            let named = fields.iter().zip(inner);
            let fields = named.map(|((name, ty), constraint)| CompiledInputField {
                name: name.as_str().into(),
                kind: kind(ty),
                constraint,
            });
            out.fields = Some(fields.collect());
        }
        _ => {}
    }
    out.presence = Presence::Required;
    out
}
