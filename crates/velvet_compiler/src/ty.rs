use crate::{Check, Env, Json, ident, need};
mod layout;
mod shape;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Ty {
    Int(i64, i64),
    Bool,
    Exact(bool),
    Float,
    Unit,
    Null,
    Text(i64, i64),
    Bytes(i64, i64),
    Instant(i64, i64),
    Labels(Vec<String>),
    List(i64, i64, Box<Ty>),
    Record(Env),
    Variant(Env),
    Tuple(Vec<Ty>),
    Option(Box<Ty>),
    Result(Box<Ty>, Box<Ty>),
}
pub fn schemas(host: &Json, cap: i64) -> Check<Env> {
    let t = host.key("types")?.object()?;
    need((1..=512).contains(&t.len()), "E_TYPES")?;
    t.iter()
        .map(|(k, v)| {
            ident(k)?;
            let ty = Ty::shape(v)?;
            ty.fits(cap)?;
            Ok((k.clone(), ty))
        })
        .collect()
}
impl Ty {
    pub fn error() -> Self {
        Self::Record(Env::from([
            ("code".into(), Self::Text(1, 64)),
            ("class".into(), Self::Text(1, 64)),
            ("cause".into(), Self::Text(0, 256)),
        ]))
    }
    pub fn field(&self, key: &str) -> Check<&Self> {
        match self {
            Self::Record(f) => f.get(key).ok_or("E_FIELD"),
            _ => Err("E_FIELD"),
        }
    }
    pub fn list(&self) -> Check<(i64, i64, &Self)> {
        if let Self::List(l, h, t) = self {
            Ok((*l, *h, t))
        } else {
            Err("E_LIST")
        }
    }
    pub fn range(&self) -> Check<(i64, i64)> {
        if let Self::Int(l, h) = self {
            Ok((*l, *h))
        } else {
            Err("E_INT")
        }
    }
    pub fn subset(&self, expected: &Self) -> bool {
        let mut stack = vec![(self, expected)];
        for _ in 0..65536 {
            let Some((a, b)) = stack.pop() else {
                return true;
            };
            if !Self::compare(a, b, &mut stack) {
                return false;
            }
        }
        false
    }
    fn compare<'a>(a: &'a Self, b: &'a Self, s: &mut Vec<(&'a Self, &'a Self)>) -> bool {
        use Ty::{
            Bytes, Exact, Instant, Int, Labels, List, Option, Record, Result, Text, Tuple, Variant,
        };
        match (a, b) {
            (Int(l, h), Int(x, y))
            | (Instant(l, h), Instant(x, y))
            | (Text(l, h), Text(x, y))
            | (Bytes(l, h), Bytes(x, y)) => x <= l && h <= y,
            (Exact(_), Self::Bool) => true,
            (Labels(xs), Labels(ys)) => xs.iter().all(|x| ys.contains(x)),
            (Labels(xs), Text(l, h)) => xs
                .iter()
                .all(|x| i64::try_from(x.len()).is_ok_and(|n| *l <= n && n <= *h)),
            (List(l, h, t), List(x, y, u)) => {
                s.push((t, u));
                x <= l && h <= y
            }
            (Record(x), Record(y)) | (Variant(x), Variant(y)) => {
                if matches!(a, Record(_)) && x.len() != y.len() {
                    return false;
                }
                for (k, v) in x {
                    let Some(t) = y.get(k) else {
                        return false;
                    };
                    s.push((v, t));
                }
                true
            }
            (Tuple(x), Tuple(y)) => {
                s.extend(x.iter().zip(y));
                x.len() == y.len()
            }
            (Option(x), Option(y)) => {
                s.push((x, y));
                true
            }
            (Result(x, y), Result(u, v)) => {
                s.push((x, u));
                s.push((y, v));
                true
            }
            _ => a == b,
        }
    }
    fn lengths(xs: &[String]) -> Check<Self> {
        let (mut l, mut h) = (i64::MAX, 0);
        for s in xs {
            let n = i64::try_from(s.len()).map_err(|_| "E_SIZE")?;
            l = l.min(n);
            h = h.max(n);
        }
        need(l <= h, "E_LABEL")?;
        Ok(Self::Text(l, h))
    }
}
mod union;
// Shared post-order traversal. Push children in reverse to preserve field order.
// The budget is per schema, independent of its runtime list cardinalities.
fn fold<N: Copy, T>(
    root: N,
    children: impl Fn(N) -> Check<Vec<N>>,
    finish: impl Fn(N, Vec<T>) -> Check<T>,
) -> Check<T> {
    let mut tasks = vec![(root, 1_u8, None)];
    let mut built = Vec::new();
    for _ in 0..8192 {
        let Some((node, depth, mark)) = tasks.pop() else {
            break;
        };
        if let Some(start) = mark {
            need(start <= built.len(), "E_TREE")?;
            let values = built.split_off(start);
            built.push(finish(node, values)?);
        } else {
            need(depth <= 16, "E_DEPTH")?;
            let parts = children(node)?;
            need(parts.len() <= 64, "E_FIELDS")?;
            tasks.push((node, depth, Some(built.len())));
            let next = depth.checked_add(1).ok_or("E_DEPTH")?;
            tasks.extend(parts.into_iter().rev().map(|n| (n, next, None)));
        }
    }
    need(tasks.is_empty() && built.len() == 1, "E_TYPE_LIMIT")?;
    built.pop().ok_or("E_TYPE")
}
