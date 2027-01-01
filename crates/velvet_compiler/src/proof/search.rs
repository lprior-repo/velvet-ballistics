//! Fourier elimination carries a nonnegative combination of the original rows.
//! Reconstruct one integer model of the premises to rule out vacuous proofs.
use super::{Check, Proof, need};
type Row = Vec<i128>;
type Witness = (u32, Vec<(u32, u32)>);
const LIMIT: &str = "E_SEARCH";
const BAD: &str = "E_UNPROVED";

fn at(r: &[i128], i: usize) -> Check<i128> {
    r.get(i).copied().ok_or(LIMIT)
}

fn gcd(mut a: u128, mut b: u128) -> Check<u128> {
    for _ in 0..=256 {
        if b == 0 {
            return Ok(a);
        }
        (a, b) = (b, a.checked_rem(b).ok_or(LIMIT)?);
    }
    Err(LIMIT)
}

fn combine(a: &[i128], b: &[i128], i: usize) -> Check<Row> {
    let u = at(b, i)?.checked_neg().ok_or(LIMIT)?;
    let v = at(a, i)?;
    let mut factor = 0;
    let mut row = Vec::with_capacity(a.len());
    for (&x, &y) in a.iter().zip(b) {
        let t = x
            .checked_mul(u)
            .and_then(|z| z.checked_add(y.checked_mul(v)?))
            .ok_or(LIMIT)?;
        factor = gcd(factor, t.unsigned_abs())?;
        row.push(t);
    }
    if factor > 1 {
        let divisor = i128::try_from(factor).map_err(|_| LIMIT)?;
        for x in &mut row {
            *x = x.checked_div(divisor).ok_or(LIMIT)?;
        }
    }
    Ok(row)
}
fn eliminate(rows: &[Row], i: usize, p: &mut Proof) -> Check<Vec<Row>> {
    let (mut plus, mut minus, mut next) = (Vec::new(), Vec::new(), Vec::new());
    for row in rows {
        match at(row, i)?.cmp(&0) {
            std::cmp::Ordering::Greater => plus.push(row),
            std::cmp::Ordering::Less => minus.push(row),
            std::cmp::Ordering::Equal => next.push(row.clone()),
        }
    }
    let pairs = plus.len().checked_mul(minus.len()).ok_or(LIMIT)?;
    need(
        pairs.checked_add(next.len()).is_some_and(|n| n <= 4096),
        LIMIT,
    )?;
    let width = rows.first().map_or(0, Vec::len);
    p.debit(width.checked_mul(pairs).ok_or(LIMIT)?)?;
    for a in plus {
        for b in &minus {
            next.push(combine(a, b, i)?);
        }
    }
    next.sort_unstable();
    next.dedup();
    Ok(next)
}

fn model(layers: &[(usize, Vec<Row>)], width: usize) -> Check<()> {
    let mut point = vec![0i128; width];
    *point.first_mut().ok_or(LIMIT)? = 1;
    for (col, rows) in layers.iter().rev() {
        let (mut lo, mut hi) = (i128::MIN, i128::MAX);
        for row in rows.iter().filter(|r| r.last() == Some(&0)) {
            let c = at(row, *col)?;
            let value = row
                .iter()
                .zip(&point)
                .try_fold(0i128, |acc, (&x, &y)| acc.checked_add(x.checked_mul(y)?))
                .ok_or(LIMIT)?;
            if c > 0 {
                lo = lo.max(
                    value
                        .checked_div_euclid(c)
                        .and_then(i128::checked_neg)
                        .ok_or(LIMIT)?,
                );
            } else if c < 0 {
                hi = hi.min(
                    value
                        .checked_div_euclid(c.checked_neg().ok_or(LIMIT)?)
                        .ok_or(LIMIT)?,
                );
            } else {
                need(value >= 0, BAD)?;
            }
        }
        need(lo <= hi, BAD)?;
        *point.get_mut(*col).ok_or(LIMIT)? = 0i128.clamp(lo, hi);
    }
    Ok(())
}
fn extract(row: &[i128], width: usize) -> Check<Witness> {
    let (scale, mults) = row.get(width..).and_then(|v| v.split_last()).ok_or(LIMIT)?;
    let mut weights = Vec::new();
    for (i, &m) in mults.iter().enumerate() {
        if m > 0 {
            weights.push((
                u32::try_from(i).map_err(|_| LIMIT)?,
                u32::try_from(m).map_err(|_| LIMIT)?,
            ));
        }
    }
    Ok((u32::try_from(*scale).map_err(|_| LIMIT)?, weights))
}
pub(super) fn solve(rows: &[Vec<i64>], goal: &[i64], p: &mut Proof) -> Check<Witness> {
    let width = goal.len();
    let n = rows.len().checked_add(1).ok_or(LIMIT)?;
    let len = n.checked_add(width).ok_or(LIMIT)?;
    let begin = p.fuel();
    p.debit(n.checked_mul(len).ok_or(LIMIT)?)?;
    let mut current = Vec::new();
    for (i, r) in rows.iter().map(Vec::as_slice).chain([goal]).enumerate() {
        let mut v = Vec::with_capacity(len);
        for &x in r {
            let t = i128::from(x);
            v.push(if i == rows.len() {
                t.checked_neg().ok_or(LIMIT)?
            } else {
                t
            });
        }
        v.extend((0..n).map(|j| i128::from(j == i)));
        current.push(v);
    }
    let mut layers = Vec::new();
    for i in (1..width).rev() {
        p.debit(current.len().checked_mul(len).ok_or(LIMIT)?)?;
        let next = eliminate(&current, i, p)?;
        layers.push((i, current));
        current = next;
        need(
            begin.checked_sub(p.fuel()).is_some_and(|x| x <= 4_000_000),
            LIMIT,
        )?;
    }
    model(&layers, width)?;
    let mut found = None;
    for r in &current {
        let (constant, scale) = (at(r, 0)?, *r.last().ok_or(LIMIT)?);
        need(scale != 0 || constant >= 0, BAD)?;
        if scale > 0 && constant <= 0 && found.is_none() {
            found = extract(r, width).ok();
        }
    }
    found.ok_or(BAD)
}
