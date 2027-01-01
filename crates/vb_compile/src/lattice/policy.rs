//! Policy checks on normalized facts. Passing them alone never grants dispatch authority.
use super::{Constraint, Field, Value, Violation, check_record, record::fault};
type Facts<'a> = &'a [(&'a str, Value<'a>)];

/// Check a positive ceiling in the shared integer domain.
///
/// # Errors
/// A zero or excessive declaration is bottom.
pub fn check_positive(n: u32, limit: u32) -> Result<(), &'static str> {
    let allowed = Constraint::integer(1, i64::from(limit));
    if allowed.admits(Value::Int(i64::from(n))) {
        Ok(())
    } else {
        Err("E_LIMIT")
    }
}

/// Intersect the requested width with both pool and item ceilings.
///
/// # Errors
/// Rejects zero, excessive capacity and invalid item counts.
pub fn check_map(items: u32, lanes: u32) -> Result<(), &'static str> {
    check_positive(items, 1_000_000)?;
    let width = Constraint::integer(1, 10_000).meet(&Constraint::integer(1, i64::from(items)));
    if !width.admits(Value::Int(i64::from(lanes))) {
        return Err("E_LIMIT");
    }
    Ok(())
}

fn req(name: &'static str, domain: Constraint) -> Field<'static> {
    Field {
        name,
        domain,
        required: true,
    }
}

fn pick<'a>(facts: Facts<'a>, name: &str) -> Option<Value<'a>> {
    facts.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
}

/// Check a normalized child map declaration. The caller checks workflow-wide label uniqueness.
///
/// # Errors
/// Rejects unknown or absent fields, nonzero captures and incompatible bounds.
pub fn check_child_map(facts: Facts<'_>) -> Result<(), Violation> {
    let fields = [
        req("label", Constraint::text(1, 40)),
        req("uses", Constraint::integer(0, 0)),
        req("max_items", Constraint::integer(1, 1_000_000)),
        req("conc", Constraint::integer(1, 10_000)),
        req("tol_cnt", Constraint::integer(0, 1_000_000)),
        req("tol_pct", Constraint::integer(0, 100)),
    ];
    check_record(&fields, facts)?;
    child_bounds(facts)
}
fn child_bounds(facts: Facts<'_>) -> Result<(), Violation> {
    if let Some(Value::Text(s)) = pick(facts, "label")
        && (!s.starts_with(|c: char| c.is_ascii_lowercase())
            || s.ends_with("__")
            || !s
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'))
    {
        return Err(fault("label", "E_LABEL"));
    }
    for field in ["conc", "tol_cnt"] {
        if let (Some(Value::Int(n)), Some(Value::Int(cap))) =
            (pick(facts, field), pick(facts, "max_items"))
            && n > cap
        {
            return Err(fault(field, "E_LIMIT"));
        }
    }
    Ok(())
}

fn forbidden(name: &str) -> bool {
    const DENY: [&str; 14] = [
        "authorization",
        "cookie",
        "host",
        "user-agent",
        "proxy-authorization",
        "content-length",
        "transfer-encoding",
        "connection",
        "keep-alive",
        "upgrade",
        "te",
        "trailer",
        "origin",
        "referer",
    ];
    let key = name.to_ascii_lowercase();
    DENY.contains(&key.as_str())
        || ["x-forwarded-", "sec-fetch-", "sec-ch-ua"]
            .iter()
            .any(|p| key.starts_with(p))
}

fn check_headers(names: &[&str]) -> Result<(), Violation> {
    if names.len() > 64 {
        return Err(fault("hdr", "E_BUDGET"));
    }
    for key in names {
        if key.is_empty()
            || key.len() > 64
            || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || forbidden(key)
        {
            return Err(fault(key, "E_HEADER"));
        }
        if names.iter().filter(|k| k.eq_ignore_ascii_case(key)).count() != 1 {
            return Err(fault(key, "E_DUPLICATE"));
        }
    }
    Ok(())
}

fn method_rules(facts: Facts<'_>) -> Result<(), Violation> {
    let safe_method = matches!(
        pick(facts, "m"),
        Some(Value::Text("GET" | "HEAD" | "OPTIONS"))
    );
    let mutation = !safe_method || pick(facts, "mutates") == Some(Value::Bool(true));
    let repeats = pick(facts, "retry") == Some(Value::Bool(true))
        || pick(facts, "rate") == Some(Value::Bool(true));
    let key = pick(facts, "idem") == Some(Value::Text("logical"));
    let dedup = pick(facts, "dedup") == Some(Value::Bool(true));
    if (mutation && repeats && !key) || (key && (!dedup || !mutation)) {
        return Err(fault("idem", "E_IDEM"));
    }
    Ok(())
}

/// Validate normalized HTTP facts including immutable host facts mutates, dedup and scheme.
/// The adapter must separately bind an allowed target and validate values at dispatch.
///
/// # Errors
/// Rejects unsupported fields, insecure schemes, invalid timing, headers and retry contracts.
pub fn check_http(facts: Facts<'_>, headers: &[&str]) -> Result<(), Violation> {
    check_record(&http_fields()?, facts)?;
    if let (Some(Value::Int(h)), Some(Value::Int(t))) = (pick(facts, "hb_s"), pick(facts, "to_s"))
        && h >= t
    {
        return Err(fault("hb_s", "E_HEARTBEAT"));
    }
    check_headers(headers)?;
    method_rules(facts)
}
fn http_fields() -> Result<[Field<'static>; 9], Violation> {
    let methods = Constraint::labels(&["GET", "POST", "PUT", "PATCH", "DELETE", "OPTIONS", "HEAD"])
        .map_err(|e| fault("m", e))?;
    let keys = Constraint::labels(&["none", "logical"]).map_err(|e| fault("idem", e))?;
    let https = Constraint::labels(&["https"]).map_err(|e| fault("scheme", e))?;
    let fields = [
        req("m", methods),
        req("scheme", https),
        req("to_s", Constraint::integer(1, 60)),
        Field {
            name: "hb_s",
            domain: Constraint::integer(1, 59),
            required: false,
        },
        req("idem", keys),
        req("retry", Constraint::BOOL),
        req("rate", Constraint::BOOL),
        req("mutates", Constraint::BOOL),
        req("dedup", Constraint::BOOL),
    ];
    Ok(fields)
}
