use super::{Check, Ty, need};
type Layout = (i64, i64, i64);
fn add(a: Layout, b: Layout) -> Check<Layout> {
    Ok((
        a.0.checked_add(b.0).ok_or("E_SIZE")?,
        a.1.checked_add(b.1).ok_or("E_SIZE")?,
        a.2.checked_add(b.2).ok_or("E_SIZE")?,
    ))
}
fn alt(a: Layout, b: Layout) -> Layout {
    (a.0.max(b.0), a.1.max(b.1), a.2.max(b.2))
}
impl Ty {
    pub fn size(&self) -> Check<i64> {
        Ok(super::fold(self, Self::children, Self::measure)?.0)
    }
    pub fn fits(&self, cap: i64) -> Check<()> {
        need(self.size()? <= cap, "E_SIZE")
    }
    fn children(&self) -> Check<Vec<&Ty>> {
        Ok(match self {
            Self::List(_, _, a) | Self::Option(a) => vec![a],
            Self::Result(a, b) => vec![a, b],
            Self::Tuple(t) => t.iter().collect(),
            Self::Record(f) | Self::Variant(f) => f.values().collect(),
            _ => vec![],
        })
    }
    fn measure(&self, parts: Vec<Layout>) -> Check<Layout> {
        let mut parts = parts.into_iter();
        if let Self::Tuple(xs) = self {
            need((1..=64).contains(&xs.len()), "E_FIELDS")?;
        }
        if let Self::Instant(l, h) = self {
            need(*l >= -62_135_596_800 && *h <= 253_402_300_799, "E_TIME")?;
        }
        let t = match self {
            Self::Bool | Self::Exact(_) | Self::Null | Self::Unit => (1, 1, 1),
            Self::Int(l, h) | Self::Instant(l, h) => {
                need(l <= h, "E_RANGE")?;
                (8, 9, 1)
            }
            Self::Float => (8, 9, 1),
            Self::Labels(xs) => {
                let Self::Text(_, n) = Self::lengths(xs)? else {
                    return Err("E_LABEL");
                };
                add((4, 5, 1), (n, n, 0))?
            }
            Self::Text(l, n) | Self::Bytes(l, n) => {
                need(*l >= 0 && l <= n, "E_LENGTH")?;
                add((4, 5, 1), (*n, *n, 0))?
            }
            Self::List(l, n, _) => {
                need(*l >= 0 && l <= n && *n <= i64::from(u32::MAX), "E_LENGTH")?;
                let (a, b, c) = parts.next().ok_or("E_TYPE")?;
                let mul = |x: i64| x.checked_mul(*n).ok_or("E_SIZE");
                add((4, 5, 1), (mul(a)?, mul(b)?, mul(c)?))?
            }
            Self::Record(m) | Self::Variant(m) => {
                let variant = matches!(self, Self::Variant(_));
                need(m.len() <= 64 && (!variant || !m.is_empty()), "E_FIELDS")?;
                let mut total = (0, 0, 0);
                for k in m.keys() {
                    let key = i64::try_from(k.len()).map_err(|_| "E_SIZE")?;
                    let row = add(add(parts.next().ok_or("E_TYPE")?, (0, 5, 1))?, (0, key, 0))?;
                    total = if variant {
                        alt(total, row)
                    } else {
                        add(total, row)?
                    };
                }
                add(total, if variant { (2, 1, 1) } else { (0, 5, 1) })?
            }
            Self::Tuple(_) => parts.try_fold((0, 5, 1), add)?,
            Self::Option(_) => add((2, 1, 1), parts.next().ok_or("E_TYPE")?)?,
            Self::Result(..) => add(
                (2, 1, 1),
                alt(parts.next().ok_or("E_TYPE")?, parts.next().ok_or("E_TYPE")?),
            )?,
        };
        need(t.1 <= 268_435_456 && t.2 <= 16_777_216, "E_SIZE")?;
        Ok(t)
    }
}
