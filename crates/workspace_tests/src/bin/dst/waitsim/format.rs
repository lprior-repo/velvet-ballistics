//! Strict grammar for wait-sim coverage lines and failure traces. Numbers are canonical,
//! keys are fixed and in order, and unknown keys, extra tokens or trailing text are errors.
use crate::number;

pub(crate) const HEADER: &str = "wait-sim-v1";
const CONFIG: &str = "max_ops=24 workflow=consecutive_waits policy=strict journal=fjall";
// max_ops bounds the generated schedule. The trace also records up to 12
// operations from the runtime's fault-free recovery suffix.
const TRACE_MAX_OPS: u64 = 24 + 12;
const OPS: [&str; 7] = [
    "Submit",
    "Tick",
    "FireFirst",
    "FireSecond",
    "ArmRefusal",
    "ArmFinishRefusal",
    "Reopen",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Ratio {
    pub(crate) hit: u64,
    pub(crate) total: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Coverage {
    pub(crate) seeds: u64,
    pub(crate) ops: u64,
    pub(crate) transitions: Ratio,
    pub(crate) faults: Ratio,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Op {
    pub(crate) index: u64,
    pub(crate) kind: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Divergence {
    pub(crate) index: u64,
    pub(crate) reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Trace {
    pub(crate) revision: String,
    pub(crate) seed: u64,
    pub(crate) ops: Vec<Op>,
    pub(crate) divergence: Divergence,
    pub(crate) expected: String,
    pub(crate) actual: String,
}

/// Accepts exactly one newline-terminated line with no carriage return and no extra newline.
fn one_line(text: &str) -> Result<&str, String> {
    let body = text
        .strip_suffix('\n')
        .ok_or("expected a newline-terminated line")?;
    if body.is_empty() || body.contains(['\n', '\r']) {
        return Err("expected exactly one line".into());
    }
    Ok(body)
}

fn keyed<'a>(field: Option<&'a str>, key: &str) -> Result<&'a str, String> {
    field
        .and_then(|f| f.strip_prefix(key)?.strip_prefix('='))
        .ok_or_else(|| format!("expected {key}=<value>"))
}

fn ratio(value: &str) -> Result<Ratio, String> {
    let (hit, total) = value.split_once('/').ok_or("expected hit/total")?;
    let (hit, total) = (number(hit)?, number(total)?);
    if total == 0 || hit > total {
        return Err("ratio needs 0 <= hit <= total with total > 0".into());
    }
    Ok(Ratio { hit, total })
}

pub(crate) fn parse_coverage(text: &str) -> Result<Coverage, String> {
    let mut parts = one_line(text)?.split(' ');
    if parts.next() != Some(HEADER) {
        return Err("wrong coverage header".into());
    }
    let seeds = number(keyed(parts.next(), "seeds")?)?;
    let ops = number(keyed(parts.next(), "ops")?)?;
    let transitions = ratio(keyed(parts.next(), "transitions")?)?;
    let faults = ratio(keyed(parts.next(), "faults")?)?;
    let digest = keyed(parts.next(), "digest")?;
    if digest.len() != 16
        || !digest
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("digest must be 16 lowercase hex digits".into());
    }
    if parts.next().is_some() {
        return Err("trailing text after digest".into());
    }
    Ok(Coverage {
        seeds,
        ops,
        transitions,
        faults,
    })
}

/// Returns the value after `key `, rejecting any other leading word.
fn value<'a>(line: &'a str, key: &str) -> Result<&'a str, String> {
    line.strip_prefix(key)
        .and_then(|rest| rest.strip_prefix(' '))
        .ok_or_else(|| format!("expected {key} line"))
}

fn non_empty(text: &str, what: &str) -> Result<String, String> {
    if text.is_empty() {
        return Err(format!("empty {what}"));
    }
    Ok(text.to_string())
}

/// Takes the next line from a slice cursor.
fn take<'a>(rest: &mut &[&'a str], what: &str) -> Result<&'a str, String> {
    let slice = *rest;
    let (first, tail) = slice
        .split_first()
        .ok_or_else(|| format!("missing {what} line"))?;
    *rest = tail;
    Ok(*first)
}

fn parse_op(line: &str, expected: u64) -> Result<Op, String> {
    let mut parts = value(line, "op")?.split(' ');
    let index = number(parts.next().ok_or("op index missing")?)?;
    let kind = parts.next().ok_or("op kind missing")?;
    if parts.next().is_some() {
        return Err("trailing text after op".into());
    }
    if index != expected {
        return Err(format!(
            "non-contiguous op index {index}, expected {expected}"
        ));
    }
    if expected >= TRACE_MAX_OPS {
        return Err(format!("more than {TRACE_MAX_OPS} trace operations"));
    }
    let kind = OPS
        .iter()
        .copied()
        .find(|known| *known == kind)
        .ok_or("unknown op kind")?;
    Ok(Op { index, kind })
}

fn parse_divergence(line: &str) -> Result<Divergence, String> {
    let (index, reason) = value(line, "divergence")?
        .split_once(' ')
        .ok_or("divergence needs an index and a reason")?;
    Ok(Divergence {
        index: number(index)?,
        reason: non_empty(reason, "divergence reason")?,
    })
}

pub(crate) fn parse_trace(text: &str) -> Result<Trace, String> {
    let body = text
        .strip_suffix('\n')
        .ok_or("trace must end with a newline")?;
    if body.contains('\r') {
        return Err("trace must not contain carriage returns".into());
    }
    let lines: Vec<&str> = body.split('\n').collect();
    let mut rest = lines.as_slice();
    if take(&mut rest, "header")? != HEADER {
        return Err("wrong trace header".into());
    }
    let revision = value(take(&mut rest, "revision")?, "revision")?;
    if revision.is_empty() || revision.contains(char::is_whitespace) {
        return Err("revision must be one non-blank token".into());
    }
    let seed = number(value(take(&mut rest, "seed")?, "seed")?)?;
    if value(take(&mut rest, "config")?, "config")? != CONFIG {
        return Err("unsupported config line".into());
    }
    let mut ops = Vec::new();
    while rest.first().is_some_and(|line| line.starts_with("op ")) {
        let expected = u64::try_from(ops.len()).map_err(|_| "too many ops")?;
        ops.push(parse_op(take(&mut rest, "op")?, expected)?);
    }
    let divergence = parse_divergence(take(&mut rest, "divergence")?)?;
    if ops.last().is_none_or(|last| divergence.index > last.index) {
        return Err("divergence must name a recorded operation".into());
    }
    let expected = non_empty(
        value(take(&mut rest, "expected")?, "expected")?,
        "expected value",
    )?;
    let actual = non_empty(value(take(&mut rest, "actual")?, "actual")?, "actual value")?;
    if !rest.is_empty() {
        return Err("trailing text after actual".into());
    }
    Ok(Trace {
        revision: revision.to_string(),
        seed,
        ops,
        divergence,
        expected,
        actual,
    })
}

/// Human-readable rendering of a validated failure trace.
pub(crate) fn show(trace: &Trace) -> String {
    let mut out = format!(
        "wait-sim failure\nrevision: {}\nseed: {}\nconfig: {CONFIG}\nops: {}\n",
        trace.revision,
        trace.seed,
        trace.ops.len()
    );
    for op in &trace.ops {
        out.push_str(&format!("  op {} {}\n", op.index, op.kind));
    }
    out.push_str(&format!(
        "first divergence: index {}: {}\nexpected: {}\nactual: {}\n",
        trace.divergence.index, trace.divergence.reason, trace.expected, trace.actual
    ));
    out
}
