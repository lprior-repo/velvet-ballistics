use super::{Check, Expr, Ty, need, ops};

/// A one-sided constructor is only legal when its consumer supplies the missing type.
pub(super) enum Out {
    Ready(Ty),
    Empty,
    None,
    Ok(Ty),
    Error(Ty),
}

impl Out {
    pub(super) fn complete(self) -> Check<Ty> {
        match self {
            Self::Ready(t) => Ok(t),
            _ => Err("E_AMBIGUOUS"),
        }
    }
    pub(super) fn fit(&self, cap: i64, left: &mut usize) -> Check<()> {
        let mut pending = vec![];
        match self {
            Self::Ready(t) => {
                t.fits(cap)?;
                pending.push(t);
            }
            Self::Empty => need(cap >= 4, "E_SIZE")?,
            Self::None => need(cap >= 2, "E_SIZE")?,
            Self::Ok(t) | Self::Error(t) => {
                Ty::Result(Box::new(t.clone()), Box::new(Ty::Unit)).fits(cap)?;
                pending.push(t);
            }
        }
        while let Some(t) = pending.pop() {
            let cost = match t {
                Ty::Labels(xs) => xs
                    .iter()
                    .map(String::len)
                    .try_fold(1usize, usize::checked_add)
                    .ok_or("E_SIZE")?,
                Ty::List(_, _, x) | Ty::Option(x) => {
                    pending.push(x);
                    1
                }
                Ty::Record(f) | Ty::Variant(f) => {
                    pending.extend(f.values());
                    1
                }
                Ty::Tuple(xs) => {
                    pending.extend(xs);
                    1
                }
                Ty::Result(a, b) => {
                    pending.push(a);
                    pending.push(b);
                    1
                }
                _ => 1,
            };
            *left = left.checked_sub(cost).ok_or("E_BUDGET")?;
        }
        Ok(())
    }
}

fn branches(a: &Out, b: &Out) -> Check<Ty> {
    use Out::{Empty, Error, None, Ready};
    match (a, b) {
        (Ready(x), Ready(y)) => x.join(y),
        (Empty, Ready(Ty::List(_, h, e))) | (Ready(Ty::List(_, h, e)), Empty) => {
            Ok(Ty::List(0, *h, e.clone()))
        }
        (None, Ready(t @ Ty::Option(_))) | (Ready(t @ Ty::Option(_)), None) => Ok(t.clone()),
        (Out::Ok(x), Error(y)) | (Error(y), Out::Ok(x)) => {
            Ok(Ty::Result(Box::new(x.clone()), Box::new(y.clone())))
        }
        (Out::Ok(x), Ready(Ty::Result(u, v))) | (Ready(Ty::Result(u, v)), Out::Ok(x)) => {
            Ok(Ty::Result(Box::new(x.join(u)?), v.clone()))
        }
        (Error(y), Ready(Ty::Result(u, v))) | (Ready(Ty::Result(u, v)), Error(y)) => {
            Ok(Ty::Result(u.clone(), Box::new(y.join(v)?)))
        }
        _ => Err("E_AMBIGUOUS"),
    }
}

fn construct(op: &str, vals: Vec<Out>) -> Check<Out> {
    let values = vals
        .into_iter()
        .map(Out::complete)
        .collect::<Check<Vec<_>>>()?;
    let n = i64::try_from(values.len()).map_err(|_| "E_SIZE")?;
    if op == "[]" {
        let mut items = values.into_iter();
        let Some(first) = items.next() else {
            return Ok(Out::Empty);
        };
        let item = items.try_fold(first, |a, b| a.join(&b))?;
        return Ok(Out::Ready(Ty::List(n, n, Box::new(item))));
    }
    need(n <= 64, "E_SIZE")?;
    if op == "tuple" {
        need(n > 0, "E_ARITY")?;
        return Ok(Out::Ready(Ty::Tuple(values)));
    }
    let keys = op
        .strip_prefix('{')
        .and_then(|r| r.strip_suffix('}'))
        .ok_or("E_FIELD")?;
    let fields = keys
        .split(',')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .zip(values)
        .collect();
    Ok(Out::Ready(Ty::Record(fields)))
}

pub(super) fn build(
    op: &str,
    args: &[Expr],
    values: Vec<Out>,
    proof: &mut super::Proof,
) -> Check<Out> {
    use Out::{Empty, None, Ready as R};
    if matches!(op, "[]" | "tuple") || op.starts_with('{') {
        return construct(op, values);
    }
    match (op, values.as_slice()) {
        ("none", []) => Ok(None),
        ("ok", [R(t)]) => Ok(Out::Ok(t.clone())),
        ("error", [R(t)]) => Ok(Out::Error(t.clone())),
        ("append", [Empty, R(t)]) => Ok(R(Ty::List(1, 1, Box::new(t.clone())))),
        ("or_default", [None, R(t)]) => Ok(R(t.clone())),
        ("ifelse", [R(t), a, b]) if ops::boolean(t) => branches(a, b).map(R),
        ("range", [R(a), R(b), R(c)]) => ops::range(a, b, c).map(R),
        (_, [R(t)]) => ops::unary(op, t).map(R),
        (_, [R(a), R(b)]) => {
            let result = ops::binary(op, a, b, args.last().ok_or("E_ARITY")?)?;
            super::bounds::emit(proof, op, a, b, &result)?;
            Ok(R(result))
        }
        _ => Err("E_TYPE"),
    }
}
