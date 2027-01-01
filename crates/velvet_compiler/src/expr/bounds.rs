//! The interval evaluator already checks all endpoint operations in i128.
//! These additional D2 witnesses replay primitive linear consequences.
use super::{Check, Proof, Ty};

pub(super) fn emit(p: &mut Proof, op: &str, a: &Ty, b: &Ty, z: &Ty) -> Check<()> {
    let (Ty::Int(l, h), Ty::Int(u, v), Ty::Int(x, y)) = (a, b, z) else {
        return Ok(());
    };
    match op {
        "/" | "%" if *u > 0 => p.goal(
            "divisor.positive",
            &[&[u.checked_neg().ok_or("E_RANGE")?, 1]],
            &[-1, 1],
        ),
        "/" | "%" => p.goal("divisor.negative", &[&[*v, -1]], &[-1, -1]),
        "+" | "-" => sum(p, op, (*l, *h), (*u, *v), (*x, *y)),
        "*" if l == h => scale(p, *l, (*u, *v), (*x, *y)),
        "*" if u == v => scale(p, *u, (*l, *h), (*x, *y)),
        "*" => p.note("product", "four checked i128 corners"),
        _ => Ok(()),
    }
}

type Range = (i64, i64);

fn sum(p: &mut Proof, op: &str, (l, h): Range, (u, v): Range, (x, y): Range) -> Check<()> {
    let (Some(a), Some(b), Some(c)) = (l.checked_neg(), u.checked_neg(), x.checked_neg()) else {
        // Negating MIN cannot fit in an i64 D2 row. Check the widened endpoints exactly.
        return p.note("sum.int_min", "checked i128 endpoints");
    };
    let rows: &[&[i64]] = &[&[a, 1, 0], &[h, -1, 0], &[b, 0, 1], &[v, 0, -1]];
    if op == "+" {
        p.goal("add.lo", rows, &[c, 1, 1])?;
        p.goal("add.hi", rows, &[y, -1, -1])
    } else {
        p.goal("sub.lo", rows, &[c, 1, -1])?;
        p.goal("sub.hi", rows, &[y, -1, 1])
    }
}

fn scale(p: &mut Proof, k: i64, (l, h): Range, (x, y): Range) -> Check<()> {
    let (Some(a), Some(b), Some(c)) = (l.checked_neg(), k.checked_neg(), x.checked_neg()) else {
        return p.note("scale.int_min", "checked i128 endpoints");
    };
    if k.unsigned_abs() > u64::from(u32::MAX) {
        return p.note("scale.wide", "checked i128 endpoints");
    }
    let rows: &[&[i64]] = &[&[a, 1], &[h, -1]];
    p.goal("scale.lo", rows, &[c, k])?;
    p.goal("scale.hi", rows, &[y, b])
}
