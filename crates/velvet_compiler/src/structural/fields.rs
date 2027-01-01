use super::*;

pub(super) fn id(s: &str) -> Check<&str> {
    crate::ident(s).map_err(|_| BAD)?;
    Ok(s)
}
pub(super) fn unsigned(raw: &str, min: i64) -> Check<i64> {
    crate::number(raw, min, 4294967295).map_err(|_| BAD)
}
pub(super) fn seconds(raw: &str) -> Check<i64> {
    unsigned(raw.strip_suffix('s').ok_or(BAD)?, 1)
}
pub(super) fn named<'a>(s: &'a str, key: &str) -> Check<&'a str> {
    let v = if key.is_empty() {
        s
    } else {
        s.strip_prefix(key)
            .and_then(|rest| rest.strip_prefix('='))
            .ok_or(BAD)?
    };
    need(!v.is_empty(), BAD)?;
    Ok(v)
}
pub(super) fn tokens<'a>(line: &'a str, op: &str) -> Check<Vec<&'a str>> {
    let body = line
        .strip_prefix(op)
        .and_then(|s| s.strip_prefix(' '))
        .ok_or(BAD)?;
    split(body, " ").map_err(|_| BAD)
}
pub(super) fn fields<'a, const N: usize>(
    s: &'a str,
    op: &str,
    keys: [&str; N],
) -> Check<[&'a str; N]> {
    let v = tokens(s, op)?;
    let mut out: [&str; N] = v.try_into().map_err(|_| BAD)?;
    for (a, k) in out.iter_mut().zip(keys) {
        *a = named(a, k)?;
    }
    Ok(out)
}
pub(super) fn bracket(s: &str) -> Check<Vec<&str>> {
    let inner = s
        .strip_prefix('[')
        .and_then(|x| x.strip_suffix(']'))
        .ok_or(BAD)?;
    let parts = split(inner, ",").map_err(|_| BAD)?;
    need(parts.len() <= 64, "E_SIZE")?;
    Ok(parts)
}
pub(super) fn parens(s: &str) -> Check<&str> {
    s.strip_prefix('(')
        .and_then(|x| x.strip_suffix(')'))
        .ok_or(BAD)
}
pub(super) fn caps(s: &str) -> Check<()> {
    let mut last = "";
    for key in bracket(s)? {
        need(id(key)? > last, "E_ORDER")?;
        last = key;
    }
    Ok(())
}
fn constraint(s: &str) -> Check<()> {
    if s == "bool" {
        return Ok(());
    }
    if s.starts_with('"') {
        for tag in split(s, "|").map_err(|_| BAD)? {
            let t = tag
                .strip_prefix('"')
                .and_then(|x| x.strip_suffix('"'))
                .ok_or(BAD)?;
            need(
                !t.is_empty()
                    && t.bytes()
                        .all(|x| x.is_ascii_alphanumeric() || b"_./-".contains(&x)),
                BAD,
            )?;
        }
        return Ok(());
    }
    let mut parts = s.split('&');
    let ty = parts.next().ok_or(BAD)?;
    need(matches!(ty, "int" | "str"), BAD)?;
    for arg in parts {
        let raw = if ty == "str" {
            arg.strip_prefix("len").ok_or(BAD)?
        } else {
            arg
        };
        let v = ["==", ">=", "<=", ">", "<"]
            .iter()
            .find_map(|op| raw.strip_prefix(op))
            .ok_or(BAD)?;
        let n = v.parse::<i64>().map_err(|_| BAD)?;
        need(n.to_string() == v && (ty == "int" || n >= 0), BAD)?;
    }
    Ok(())
}
pub(super) fn contracts(raw: &str) -> Check<Names> {
    let mut out = Names::new();
    for c in bracket(raw)? {
        let path = if let Some((path, a)) = c.split_once(':') {
            constraint(parens(a)?)?;
            path
        } else {
            c
        };
        for part in path.split('.') {
            id(part)?;
        }
        need(out.last().is_none_or(|k| k.as_str() < path), "E_ORDER")?;
        out.insert(path.into());
    }
    Ok(out)
}

fn syntactic_calls(s: &str) -> Check<()> {
    let mut quoted = false;
    let mut escape = false;
    let mut start = None;
    for (i, c) in s.char_indices() {
        if quoted {
            quoted = escape || c != '"';
            escape = !escape && c == '\\';
        } else if c.is_ascii_alphanumeric() || c == '_' {
            start.get_or_insert(i);
        } else {
            if c == '('
                && let Some(a) = start
            {
                let prefix = s.get(..a).ok_or(BAD)?;
                let name = s.get(a..i).ok_or(BAD)?;
                if !prefix.ends_with('.') {
                    need(intrinsic(name), "E_INTRINSIC")?;
                }
            }
            need(
                c != '|' || !s.get(i..).is_some_and(|t| t.starts_with("|>")),
                BAD,
            )?;
            start = None;
            quoted = c == '"';
        }
    }
    Ok(())
}

fn intrinsic(s: &str) -> bool {
    matches!(
        s,
        "ifelse"
            | "len"
            | "get"
            | "append"
            | "contains"
            | "some"
            | "none"
            | "or_default"
            | "match_option"
            | "ok"
            | "error"
            | "match_result"
            | "map"
            | "filter"
            | "fold"
            | "range"
            | "partition"
            | "unique"
            | "merge"
            | "concat"
            | "split"
            | "decimal"
            | "bytes_len"
            | "encode64"
            | "decode64"
            | "glob"
            | "is_some"
            | "tag"
            | "tuple"
            | "at"
            | "variant"
            | "payload"
    )
}
pub(super) fn reads(raw: &str) -> Check<Names> {
    syntactic_calls(raw)?;
    let refs = crate::expr::reads(raw).map_err(|e| if e == "E_FIELD" { "E_ORDER" } else { BAD })?;
    refs.into_iter()
        .map(|s| {
            need(s != "v", "E_USES")?;
            if let Some(slot) = s.strip_prefix("v.") {
                need(slot.split('.').next() != Some("in"), "E_SCOPE")?;
                return Ok(slot.split('.').next().ok_or(BAD)?.to_owned());
            }
            Ok(s)
        })
        .collect()
}
