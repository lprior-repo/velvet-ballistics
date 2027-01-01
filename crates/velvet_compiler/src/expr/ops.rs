use super::{Check, Expr, Ty, need};
const OVER: &str = "E_OVERFLOW";
const TYPE: &str = "E_TYPE";

fn narrow(n: i128) -> Check<i64> {
    i64::try_from(n).map_err(|_| OVER)
}

pub(super) fn math(op: &str, a: &Ty, b: &Ty) -> Check<Ty> {
    let ((l, h), (u, v)) = (a.range()?, b.range()?);
    if matches!(op, "/" | "%") {
        need(u > 0 || v < 0, "E_DIV_ZERO")?;
    }
    if op == "%" && (l != h || u != v) {
        let bound = i128::from(u)
            .abs()
            .max(i128::from(v).abs())
            .checked_sub(1)
            .ok_or(OVER)?;
        return Ok(Ty::Int(0, narrow(bound)?));
    }
    let (mut lo, mut hi) = (i64::MAX, i64::MIN);
    for (x, y) in [(l, u), (l, v), (h, u), (h, v)] {
        let (x, y) = (i128::from(x), i128::from(y));
        let z = match op {
            "+" => x.checked_add(y),
            "-" => x.checked_sub(y),
            "*" => x.checked_mul(y),
            "/" => x.checked_div_euclid(y),
            "%" => x.checked_rem_euclid(y),
            _ => return Err(TYPE),
        }
        .ok_or(OVER)?;
        let z = narrow(z)?;
        lo = lo.min(z);
        hi = hi.max(z);
    }
    Ok(Ty::Int(lo, hi))
}

pub(super) fn boolean(t: &Ty) -> bool {
    matches!(t, Ty::Bool | Ty::Exact(_))
}

fn text(t: &Ty) -> Check<(i64, i64)> {
    match t {
        Ty::Text(a, b) => Ok((*a, *b)),
        Ty::Labels(xs) => {
            need(!xs.is_empty(), TYPE)?;
            xs.iter().try_fold((i64::MAX, 0), |(lo, hi), label| {
                let n = i64::try_from(label.len()).map_err(|_| OVER)?;
                Ok((lo.min(n), hi.max(n)))
            })
        }
        _ => Err(TYPE),
    }
}

fn encoded(n: i64) -> Check<i64> {
    n.checked_add(2)
        .and_then(|x| x.checked_div(3))
        .and_then(|x| x.checked_mul(4))
        .ok_or(OVER)
}

pub(super) fn unary(op: &str, t: &Ty) -> Check<Ty> {
    match (op, t) {
        ("neg", Ty::Int(a, b)) => Ok(Ty::Int(
            b.checked_neg().ok_or(OVER)?,
            a.checked_neg().ok_or(OVER)?,
        )),
        ("neg", Ty::Float) => Ok(Ty::Float),
        ("!", _) if boolean(t) => Ok(Ty::Bool),
        ("some", _) => Ok(Ty::Option(Box::new(t.clone()))),
        ("is_some", Ty::Option(_)) => Ok(Ty::Bool),
        ("len", Ty::List(lo, hi, _)) => Ok(Ty::Int(*lo, *hi)),
        ("unique", Ty::List(lo, hi, v)) => Ok(Ty::List(i64::from(*lo > 0), *hi, v.clone())),
        ("decimal", Ty::Int(..)) => Ok(Ty::Text(1, 20)),
        ("tag", Ty::Variant(v)) => Ok(Ty::Labels(v.keys().cloned().collect())),
        ("bytes_len", Ty::Bytes(a, b)) => Ok(Ty::Int(*a, *b)),
        ("bytes_len", _) => {
            let (a, b) = text(t)?;
            Ok(Ty::Int(a, b))
        }
        ("encode64", Ty::Bytes(a, b)) => Ok(Ty::Text(encoded(*a)?, encoded(*b)?)),
        ("decode64", _) => {
            let hi = text(t)?
                .1
                .checked_div(4)
                .and_then(|v| v.checked_mul(3))
                .ok_or(OVER)?;
            Ok(Ty::Result(
                Box::new(Ty::Bytes(0, hi)),
                Box::new(Ty::Labels(vec!["InvalidBase64".into()])),
            ))
        }
        _ => Err(TYPE),
    }
}

fn valid_glob(p: &str) -> bool {
    let mut escape = false;
    for ch in p.chars() {
        if escape && !matches!(ch, '*' | '\\') {
            return false;
        }
        escape = !escape && ch == '\\';
    }
    !escape
}

fn texts(op: &str, a: &Ty, b: &Ty) -> Check<Ty> {
    let ((lo, hi), (l, h)) = (text(a)?, text(b)?);
    if let ("concat", Ty::Labels(x), Ty::Labels(y)) = (op, a, b)
        && let ([left], [right]) = (x.as_slice(), y.as_slice())
        && hi.checked_add(h).is_some_and(|n| n <= 16_384)
    {
        return Ok(Ty::Labels(vec![format!("{left}{right}")]));
    }
    match op {
        "concat" => Ok(Ty::Text(
            lo.checked_add(l).ok_or(OVER)?,
            hi.checked_add(h).ok_or(OVER)?,
        )),
        "split" => Ok(Ty::List(
            1,
            hi.checked_add(1).ok_or(OVER)?,
            Box::new(Ty::Text(0, hi)),
        )),
        "glob" if matches!(b,Ty::Labels(xs) if xs.iter().all(|x|valid_glob(x))) => Ok(Ty::Bool),
        _ => Err("E_UNPROVED"),
    }
}

fn ceil(n: i128, d: i128) -> Check<i64> {
    let n = n.max(0);
    let rounded = n
        .checked_add(d)
        .and_then(|i| i.checked_sub(1))
        .ok_or(OVER)?;
    narrow(rounded.checked_div(d).ok_or(OVER)?)
}

fn chunk(a: &Ty, b: &Ty) -> Check<Ty> {
    let (l, h, item) = a.list()?;
    let (x, y) = b.range()?;
    need(x > 0, "E_DOMAIN")?;
    let min = ceil(i128::from(l), i128::from(y))?;
    let max = ceil(i128::from(h), i128::from(x))?;
    let batch = Ty::List(0, h.min(y), Box::new(item.clone()));
    Ok(Ty::List(min, max, Box::new(batch)))
}

pub(super) fn range(start: &Ty, stop: &Ty, step: &Ty) -> Check<Ty> {
    let ((a, b), (c, d), (s, t)) = (start.range()?, stop.range()?, step.range()?);
    need(s > 0 || t < 0, "E_DOMAIN")?;
    let (a, b, c, d) = (i128::from(a), i128::from(b), i128::from(c), i128::from(d));
    let (u, v) = (i128::from(s).abs(), i128::from(t).abs());
    let (min, max, lo, hi) = if s > 0 {
        (
            c.checked_sub(b),
            d.checked_sub(a),
            Some(a),
            d.checked_sub(1),
        )
    } else {
        (
            a.checked_sub(d),
            b.checked_sub(c),
            c.checked_add(1),
            Some(b),
        )
    };
    let least = ceil(min.ok_or(OVER)?, u.max(v))?;
    let most = ceil(max.ok_or(OVER)?, u.min(v))?;
    let ty = if most == 0 {
        Ty::Int(0, 0)
    } else {
        Ty::Int(narrow(lo.ok_or(OVER)?)?, narrow(hi.ok_or(OVER)?)?)
    };
    Ok(Ty::List(least, most, Box::new(ty)))
}

pub(super) fn binary(op: &str, a: &Ty, b: &Ty, key: &Expr) -> Check<Ty> {
    match (op, a, b, key) {
        ("+" | "-" | "*" | "/" | "%", _, _, _) => math(op, a, b),
        ("&&" | "||", _, _, _) if boolean(a) && boolean(b) => Ok(Ty::Bool),
        ("==" | "!=", _, _, _) => a.join(b).map(|_| Ty::Bool),
        (
            ">" | ">=" | "<" | "<=",
            Ty::Int(..)
            | Ty::Bool
            | Ty::Exact(_)
            | Ty::Float
            | Ty::Instant(..)
            | Ty::Text(..)
            | Ty::Labels(_),
            _,
            _,
        ) => a.join(b).map(|_| Ty::Bool),
        ("concat" | "glob" | "split", _, _, _) => texts(op, a, b),
        ("or_default", Ty::Option(x), _, _) => x.join(b),
        ("merge", Ty::Record(x), Ty::Record(y), _) => {
            let mut fields = x.clone();
            for (k, v) in y {
                if let Some(prior) = x.get(k) {
                    prior.join(v)?;
                }
                fields.insert(k.clone(), v.clone());
            }
            need(fields.len() <= 64, "E_FIELDS")?;
            Ok(Ty::Record(fields))
        }
        ("contains", Ty::List(_, _, x), _, _) => x.join(b).map(|_| Ty::Bool),
        ("append", Ty::List(l, h, x), _, _) => Ok(Ty::List(
            l.checked_add(1).ok_or(OVER)?,
            h.checked_add(1).ok_or(OVER)?,
            Box::new(x.join(b)?),
        )),
        ("get", Ty::List(_, _, x), Ty::Int(..), _) => Ok(Ty::Option(x.clone())),
        ("partition", _, _, _) => chunk(a, b),
        ("at", Ty::Tuple(xs), _, Expr::Int(i)) => {
            let pos = usize::try_from(*i).map_err(|_| "E_INDEX")?;
            xs.get(pos).cloned().ok_or("E_INDEX")
        }
        ("payload", Ty::Variant(v), _, Expr::Text(k)) => {
            Ok(Ty::Option(Box::new(v.get(k).ok_or("E_TAG")?.clone())))
        }
        _ => Err(TYPE),
    }
}
