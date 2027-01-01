use super::{Constraint, MAX_FIELDS};
type Checked<T> = Result<T, &'static str>;

/// Parse one compact Velvet annotation. String union members use a restricted ASCII alphabet.
///
/// # Errors
/// Rejects malformed, unsorted, over-budget or empty constraints.
pub fn parse_constraint(text: &str) -> Checked<Constraint> {
    if text.len() > 4096 || !text.is_ascii() {
        return Err("E_BUDGET");
    }
    if text.starts_with('"') {
        return labels(text);
    }
    let mut parts = text.split('&');
    let kind = parts.next().ok_or("E_TYPE")?;
    let mut value = base(kind, text)?;
    for (i, part) in parts.enumerate() {
        if i >= 16 {
            return Err("E_BUDGET");
        }
        value = value.meet(&bound(part, kind == "str")?);
    }
    if value == Constraint::BOTTOM {
        return Err("E_BOTTOM");
    }
    Ok(value)
}
fn base(kind: &str, text: &str) -> Checked<Constraint> {
    Ok(match kind {
        "int" => Constraint::integer(i64::MIN, i64::MAX),
        "str" => Constraint::text(0, i64::from(u32::MAX)),
        "bool" if text == "bool" => return Ok(Constraint::BOOL),
        _ => return Err("E_TYPE"),
    })
}

fn labels(text: &str) -> Checked<Constraint> {
    let mut names = Vec::new();
    for member in text.split('|') {
        if names.len() >= MAX_FIELDS {
            return Err("E_BUDGET");
        }
        let s = member
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .ok_or("E_LABEL")?;
        if s.is_empty()
            || !s
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-./".contains(&b))
        {
            return Err("E_LABEL");
        }
        if names.last().is_some_and(|last| *last >= s) {
            return Err("E_ORDER");
        }
        names.push(s);
    }
    Constraint::labels(&names)
}

fn bound(part: &str, length: bool) -> Checked<Constraint> {
    let test = if length {
        part.strip_prefix("len").ok_or("E_LENGTH")?
    } else {
        part
    };
    let i = test
        .find(|c: char| c == '-' || c.is_ascii_digit())
        .ok_or("E_LITERAL")?;
    let (op, raw) = test.split_at(i);
    let n = raw.parse::<i64>().map_err(|_| "E_LITERAL")?;
    if n.to_string() != raw || (length && !(0..=i64::from(u32::MAX)).contains(&n)) {
        return Err("E_LITERAL");
    }
    interval(op, n, length)
}
fn interval(op: &str, n: i64, length: bool) -> Checked<Constraint> {
    let (lo, hi) = match op {
        ">" => (n.checked_add(1).ok_or("E_BOTTOM")?, i64::MAX),
        "<" => (i64::MIN, n.checked_sub(1).ok_or("E_BOTTOM")?),
        ">=" => (n, i64::MAX),
        "<=" => (i64::MIN, n),
        "==" => (n, n),
        _ => return Err("E_OPERATOR"),
    };
    Ok(if length {
        Constraint::text(lo, hi)
    } else {
        Constraint::integer(lo, hi)
    })
}
