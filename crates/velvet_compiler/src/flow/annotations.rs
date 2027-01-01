use super::*;

pub(super) fn parse(raw: &str) -> R<Env> {
    let mut out = Env::new();
    for item in fields(raw)? {
        let (key, val) = item.split_once(':').ok_or("E_ANNOTATION")?;
        for part in key.split('.') {
            id(part)?;
        }
        let domain = constraint(wrap(val, '(', ')')?)?;
        need(out.insert(key.to_owned(), domain).is_none(), "E_DUPLICATE")?;
    }
    Ok(out)
}

fn labels(raw: &str) -> R<Ty> {
    let mut out = Vec::new();
    for label in raw.split('|') {
        let value = wrap(label, '"', '"')?;
        need(
            (1..=1024).contains(&value.len()) && out.len() < 64,
            "E_LABEL",
        )?;
        need(
            value
                .bytes()
                .all(|x| x.is_ascii_alphanumeric() || b"_./-".contains(&x)),
            "E_LABEL",
        )?;
        need(
            out.last().is_none_or(|prev: &String| prev.as_str() < value),
            "E_ORDER",
        )?;
        out.push(value.to_owned());
    }
    Ok(Ty::Labels(out))
}

fn constraint(raw: &str) -> R<Ty> {
    need(raw.len() <= 4096, "E_LIMIT")?;
    if raw == "bool" {
        return Ok(Ty::Bool);
    }
    if raw.starts_with('"') {
        return labels(raw);
    }
    let mut clauses = raw.split('&');
    let text = match clauses.next() {
        Some("str") => true,
        Some("int") => false,
        _ => return Err("E_TYPE"),
    };
    let (mut lo, mut hi) = if text {
        (0, i64::from(u32::MAX))
    } else {
        (i64::MIN, i64::MAX)
    };
    for (i, c) in clauses.enumerate() {
        need(i < 16, "E_LIMIT")?;
        let term = if text {
            c.strip_prefix("len").ok_or("E_TERM")?
        } else {
            c
        };
        let op = ["<=", ">=", "==", "<", ">"]
            .into_iter()
            .find(|prefix| term.starts_with(prefix))
            .ok_or("E_TERM")?;
        let arg = term.strip_prefix(op).ok_or("E_TERM")?;
        let n = arg.parse::<i64>().map_err(|_| "E_TERM")?;
        need(
            arg == n.to_string() && (!text || u32::try_from(n).is_ok()),
            "E_BOUND",
        )?;
        if matches!(op, ">" | ">=" | "==") {
            lo = lo.max(n.checked_add(i64::from(op == ">")).ok_or("E_RANGE")?);
        }
        if matches!(op, "<" | "<=" | "==") {
            hi = hi.min(n.checked_sub(i64::from(op == "<")).ok_or("E_RANGE")?);
        }
    }
    need(lo <= hi, "E_BOTTOM")?;
    Ok(if text {
        Ty::Text(lo, hi)
    } else {
        Ty::Int(lo, hi)
    })
}

pub(super) fn check(anns: &Env, reads: &BTreeSet<String>, env: &Env, updates: &Env) -> R<()> {
    for (key, grant) in anns {
        let ty = if let Some(ty) = updates.get(key) {
            ty
        } else if key == "in" || key.starts_with("in.") {
            need(reads.contains(key), "E_UNUSED")?;
            let mut ty = env.get("in").ok_or("E_INPUT")?;
            for field in key.split('.').skip(1) {
                ty = ty.field(field)?;
            }
            ty
        } else {
            need(
                reads.iter().any(|r| r.split('.').take(2).eq(["v", key])),
                "E_UNUSED",
            )?;
            env.get("v").ok_or("E_SLOT")?.field(key)?
        };
        need(ty.subset(grant), "E_ANNOTATION")?;
    }
    Ok(())
}
