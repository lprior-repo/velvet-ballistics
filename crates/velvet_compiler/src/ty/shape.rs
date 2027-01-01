use super::{Check, Json, Ty, ident, need};
impl Ty {
    pub fn shape(j: &Json) -> Check<Self> {
        let ty = super::fold(j, json_children, Self::decode)?;
        ty.fits(i64::MAX)?;
        Ok(ty)
    }
    fn decode(j: &Json, parts: Vec<Ty>) -> Check<Self> {
        let mut parts = parts.into_iter();
        if let Json::Text(s) = j {
            return match s.as_str() {
                "bool" => Ok(Self::Bool),
                "float" => Ok(Self::Float),
                "unit" => Ok(Self::Unit),
                "null" => Ok(Self::Null),
                _ => Err("E_SCHEMA"),
            };
        }
        let (k, args) = j.array()?.split_first().ok_or("E_SCHEMA")?;
        Ok(match (k.text()?, args) {
            ("int", [a, b]) => Self::Int(a.int()?, b.int()?),
            ("instant", [a, b]) => {
                need(
                    a.int()? >= -62_135_596_800 && b.int()? <= 253_402_300_799,
                    "E_INSTANT",
                )?;
                Self::Instant(a.int()?, b.int()?)
            }
            ("text", [a, b]) => Self::Text(a.int()?, b.int()?),
            ("bytes", [a, b]) => Self::Bytes(a.int()?, b.int()?),
            ("bool_is", [a]) => Self::Exact(a.boolean()?),
            ("list", [a, b, _]) => {
                Self::List(a.int()?, b.int()?, Box::new(parts.next().ok_or("E_TYPE")?))
            }
            ("option", [_]) => Self::Option(Box::new(parts.next().ok_or("E_TYPE")?)),
            ("result", [_, _]) => Self::Result(
                Box::new(parts.next().ok_or("E_TYPE")?),
                Box::new(parts.next().ok_or("E_TYPE")?),
            ),
            ("tuple", ts) if (1..=64).contains(&ts.len()) => Self::Tuple(parts.collect()),
            (tag @ ("record" | "variant"), [m]) => {
                let fields = m.object()?.keys().cloned().zip(parts).collect();
                if tag == "record" {
                    Self::Record(fields)
                } else {
                    Self::Variant(fields)
                }
            }
            ("labels", [a]) => return decode_labels(a),
            _ => return Err("E_SCHEMA"),
        })
    }
}
fn json_children(j: &Json) -> Check<Vec<&Json>> {
    if matches!(j, Json::Text(_)) {
        return Ok(vec![]);
    }
    let (kind, args) = j.array()?.split_first().ok_or("E_SCHEMA")?;
    Ok(match (kind.text()?, args) {
        ("list", [_, _, x]) => vec![x],
        ("option" | "result" | "tuple", v) if v.len() <= 64 => v.iter().collect(),
        ("record" | "variant", [m]) => {
            need(m.object()?.len() <= 64, "E_FIELDS")?;
            for k in m.object()?.keys() {
                ident(k)?;
            }
            m.object()?.values().collect()
        }
        _ => Vec::new(),
    })
}
fn decode_labels(a: &Json) -> Check<Ty> {
    let mut labels = Vec::new();
    need((1..=64).contains(&a.array()?.len()), "E_LABEL")?;
    for v in a.array()? {
        let s = v.text()?;
        need(
            (1..=1024).contains(&s.len())
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_./-".contains(&c)),
            "E_LABEL",
        )?;
        labels.push(s.to_owned());
    }
    need(
        labels.windows(2).all(|w| matches!(w,[a,b] if a<b)),
        "E_LABEL",
    )?;
    Ok(Ty::Labels(labels))
}
