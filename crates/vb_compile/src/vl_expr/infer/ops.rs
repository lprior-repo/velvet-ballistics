use super::{Checked, Ty, types::join};

pub(super) fn unary(op: &str, t: &Ty) -> Checked<Ty> {
    match (op, t) {
        ("!", Ty::Bool) | ("is_some", Ty::Option(_)) => Ok(Ty::Bool),
        ("some", _) => Ok(Ty::Option(Box::new(t.clone()))),
        ("neg", Ty::Int(lo, hi)) => Ok(Ty::Int(
            hi.checked_neg().ok_or("E_OVERFLOW")?,
            lo.checked_neg().ok_or("E_OVERFLOW")?,
        )),
        ("len", Ty::List(_, lo, hi)) | ("bytes_len", Ty::Text(lo, hi)) => {
            Ok(Ty::Int(i64::from(*lo), i64::from(*hi)))
        }
        ("decimal", Ty::Int(..)) => Ok(Ty::Text(1, 20)),
        _ => Err("E_TYPE"),
    }
}

pub(super) fn binary(op: &str, left: &Ty, right: &Ty) -> Checked<Ty> {
    match (op, left, right) {
        ("==" | "!=", _, _) => join(left, right).map(|_| Ty::Bool),
        ("<" | "<=" | ">" | ">=", Ty::Int(..) | Ty::Text(..) | Ty::Bool, _) => {
            join(left, right).map(|_| Ty::Bool)
        }
        ("&&" | "||", Ty::Bool, Ty::Bool) => Ok(Ty::Bool),
        ("or_default", Ty::Option(t), _) => join(t, right),
        ("contains", Ty::List(t, ..), _) => join(t, right).map(|_| Ty::Bool),
        ("get", Ty::List(t, ..), Ty::Int(..)) => Ok(Ty::Option(t.clone())),
        ("append", Ty::List(t, a, b), _) => Ok(Ty::List(
            Box::new(join(t, right)?),
            add(*a, 1)?,
            add(*b, 1)?,
        )),
        ("concat", Ty::Text(a, b), Ty::Text(c, d)) => Ok(Ty::Text(add(*a, *c)?, add(*b, *d)?)),
        (_, Ty::Int(a, b), Ty::Int(c, d)) => interval(op, *a, *b, *c, *d),
        _ => Err("E_TYPE"),
    }
}

fn add(a: u32, b: u32) -> Checked<u32> {
    a.checked_add(b).ok_or("E_SIZE")
}

// For a nonzero divisor of fixed sign, quotient extrema occur at corners.
// Remainder has discontinuities, so bound it by the largest magnitude minus one.
fn interval(op: &str, a: i64, b: i64, c: i64, d: i64) -> Checked<Ty> {
    if matches!(op, "/" | "%") && c <= 0 && d >= 0 {
        return Err("E_DIV_ZERO");
    }
    if op == "%" {
        let max = c
            .unsigned_abs()
            .max(d.unsigned_abs())
            .checked_sub(1)
            .ok_or("E_DIV_ZERO")?;
        return Ok(Ty::Int(0, i64::try_from(max).map_err(|_| "E_OVERFLOW")?));
    }
    corners(op, a, b, c, d)
}

fn corners(op: &str, a: i64, b: i64, c: i64, d: i64) -> Checked<Ty> {
    let mut lo = i64::MAX;
    let mut hi = i64::MIN;
    for (x, y) in [(a, c), (a, d), (b, c), (b, d)] {
        let bound = match op {
            "+" => x.checked_add(y),
            "-" => x.checked_sub(y),
            "*" => x.checked_mul(y),
            "/" => x.checked_div_euclid(y),
            _ => return Err("E_TYPE"),
        }
        .ok_or("E_OVERFLOW")?;
        lo = lo.min(bound);
        hi = hi.max(bound);
    }
    Ok(Ty::Int(lo, hi))
}
