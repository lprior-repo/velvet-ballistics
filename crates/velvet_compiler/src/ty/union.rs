use super::{Check, Ty, fold, need};
use Ty::{Bytes, Exact, Instant, Int, Labels, List, Record, Text, Tuple, Variant};

type Pair<'a> = (&'a Ty, &'a Ty);
fn pairs<'a>((l, r): Pair<'a>) -> Check<Vec<Pair<'a>>> {
    Ok(match (l, r) {
        (List(_, _, a), List(_, _, b)) | (Ty::Option(a), Ty::Option(b)) => vec![(a, b)],
        (Ty::Result(x, y), Ty::Result(u, v)) => vec![(x, u), (y, v)],
        (Tuple(a), Tuple(b)) if a.len() == b.len() => a.iter().zip(b).collect(),
        (Record(a), Record(b)) if a.keys().eq(b.keys()) => a.values().zip(b.values()).collect(),
        (Variant(a), Variant(b)) => a
            .iter()
            .filter_map(|(k, v)| b.get(k).map(|t| (v, t)))
            .collect(),
        _ => Vec::new(),
    })
}
fn build((a, b): Pair<'_>, mut values: Vec<Ty>) -> Check<Ty> {
    if a == b {
        return Ok(a.clone());
    }
    Ok(match (a, b) {
        (Ty::Bool | Exact(_), Ty::Bool | Exact(_)) => Ty::Bool,
        (Int(l, h), Int(x, y)) => Int(*l.min(x), *h.max(y)),
        (Text(l, h), Text(x, y)) => Text(*l.min(x), *h.max(y)),
        (Instant(l, h), Instant(x, y)) => Instant(*l.min(x), *h.max(y)),
        (Bytes(l, h), Bytes(x, y)) => Bytes(*l.min(x), *h.max(y)),
        (Labels(xs), Labels(ys)) => {
            let mut all = xs.clone();
            all.extend(ys.iter().cloned());
            all.sort();
            all.dedup();
            if all.len() <= 64 {
                Labels(all)
            } else {
                Ty::lengths(&all)?
            }
        }
        (Labels(v), Text(x, y)) | (Text(x, y), Labels(v)) => {
            let Text(l, h) = Ty::lengths(v)? else {
                return Err("E_TYPE");
            };
            Text(l.min(*x), h.max(*y))
        }
        (List(l, h, _), List(x, y, _)) => List(
            *l.min(x),
            *h.max(y),
            Box::new(values.pop().ok_or("E_TYPE")?),
        ),
        (Ty::Option(_), Ty::Option(_)) => Ty::Option(Box::new(values.pop().ok_or("E_TYPE")?)),
        (Ty::Result(..), Ty::Result(..)) => {
            let err = values.pop().ok_or("E_TYPE")?;
            Ty::Result(Box::new(values.pop().ok_or("E_TYPE")?), Box::new(err))
        }
        (Tuple(x), Tuple(y)) if x.len() == y.len() => Tuple(values),
        (Record(x), Record(y)) if x.keys().eq(y.keys()) => {
            Record(x.keys().cloned().zip(values).collect())
        }
        (Variant(x), Variant(y)) => {
            let mut m = x.clone();
            m.extend(y.clone());
            need(m.len() <= 64, "E_FIELDS")?;
            m.extend(x.keys().filter(|k| y.contains_key(*k)).cloned().zip(values));
            Variant(m)
        }
        _ => return Err("E_JOIN"),
    })
}
impl Ty {
    pub fn join(&self, other: &Self) -> Check<Self> {
        self.fits(i64::MAX)?;
        other.fits(i64::MAX)?;
        let joined = fold((self, other), pairs, build)?;
        joined.fits(i64::MAX)?;
        Ok(joined)
    }
}
