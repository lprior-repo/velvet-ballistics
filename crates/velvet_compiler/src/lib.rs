//! Bounded offline Velvet compiler. Inputs never acquire execution authority.
#![forbid(unsafe_code)]
use std::collections::BTreeMap;
mod coverage;
mod json;
mod proof;
mod ty;
pub use json::Json;
pub use proof::Proof;
pub use ty::{Ty, schemas};
/// The checker version that a plan is bound to.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub type Env = BTreeMap<String, Ty>;
pub type Check<T> = Result<T, &'static str>;
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cost {
    pub work: i64,
    pub lanes: i64,
    pub space: i64,
    pub sends: i64,
}

pub fn need(ok: bool, error: &'static str) -> Check<()> {
    if ok { Ok(()) } else { Err(error) }
}
pub fn ident(s: &str) -> Check<()> {
    need(
        s.len() <= 64
            && !s.ends_with("__")
            && !matches!(s, "true" | "false" | "unit" | "null")
            && s.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
            && s.bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_'),
        "E_IDENT",
    )
}
pub fn number(s: &str, lo: i64, hi: i64) -> Check<i64> {
    need(
        s.len() <= 19 && (s == "0" || !s.starts_with('0')) && s.bytes().all(|x| x.is_ascii_digit()),
        "E_NUMBER",
    )?;
    let n = s.parse().map_err(|_| "E_NUMBER")?;
    need(lo <= n && n <= hi, "E_RANGE")?;
    Ok(n)
}
pub fn split<'a>(s: &'a str, delimiter: &str) -> Check<Vec<&'a str>> {
    need(!delimiter.is_empty() && s.len() <= 1_048_576, "E_SIZE")?;
    if s.is_empty() {
        return Ok(Vec::new());
    }
    let (mut parts, mut stack) = (Vec::new(), Vec::new());
    let (mut quote, mut escape, mut start) = (false, false, 0);
    for (i, c) in s.char_indices() {
        if i < start {
            continue;
        }
        if quote {
            quote = escape || c != '"';
            escape = !escape && c == '\\';
        } else if stack.is_empty() && s.get(i..).is_some_and(|t| t.starts_with(delimiter)) {
            need(parts.len() < 4096, "E_ARITY")?;
            parts.push(s.get(start..i).ok_or("E_SPLIT")?);
            start = i.checked_add(delimiter.len()).ok_or("E_SIZE")?;
        } else {
            match c {
                '"' => quote = true,
                '(' => stack.push(')'),
                '[' => stack.push(']'),
                '{' => stack.push('}'),
                ')' | ']' | '}' => need(stack.pop() == Some(c), "E_DELIMITER")?,
                _ => {}
            }
            need(stack.len() <= 64, "E_DEPTH")?;
        }
    }
    need(!quote && stack.is_empty(), "E_DELIMITER")?;
    parts.push(s.get(start..).ok_or("E_SPLIT")?);
    Ok(parts)
}
pub fn call(s: &str) -> Check<(&str, Vec<&str>)> {
    let (name, rest) = s.split_once('(').ok_or("E_CALL")?;
    ident(name)?;
    let args = split(rest.strip_suffix(')').ok_or("E_CALL")?, ",")?;
    need(
        args.len() <= 128 && args.iter().all(|x| !x.is_empty()),
        "E_ARITY",
    )?;
    Ok((name, args))
}
pub mod expr;
pub use expr::Expr;
pub mod flow;
pub mod ops;
mod plan;
fn flow_host(host: &Json) -> Check<()> {
    host.keys(&[
        "profile", "approved", "root", "post", "types", "grants", "observe", "returns", "limits",
        "errors",
    ])?;
    need(host.key("profile")?.text()? == "vl-proof-1", "E_PROFILE")
}

#[derive(Debug)]
pub struct Evidence {
    pub cost: Cost,
    pub proof: Proof,
    bytes: Vec<u8>,
}

impl Evidence {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}
pub fn compile(source: &str, policy: &str) -> Check<Evidence> {
    need(
        source.len() <= 1_048_576
            && source.ends_with('\n')
            && source.chars().all(|c| c == '\n' || !c.is_control()),
        "E_SOURCE",
    )?;
    need(source.lines().all(|s| s.len() < 16384), "E_LINE")?;
    let host = Json::parse(policy)?;
    need(host.key("approved")?.text()? == source, "E_POLICY")?;
    let mut proof = Proof::new(host.key("limits")?.key("fuel")?.int()?)?;
    proof.debit(source.len())?;
    proof.debit(policy.len())?;
    let cost = match host.key("profile")?.text()? {
        "vl-proof-1" => {
            flow_host(&host)?;
            flow::compile(source, &host, &mut proof)?.2
        }
        "vl-plan-1.5" => plan::compile(source, &host, &mut proof)?,
        _ => return Err("E_PROFILE"),
    };
    let mut bytes = b"VLRS1".to_vec();
    for n in [cost.work, cost.lanes, cost.space, cost.sends] {
        bytes.extend(n.to_be_bytes());
    }
    proof::blob(&mut bytes, source.as_bytes())?;
    proof::blob(&mut bytes, policy.as_bytes())?;
    proof::blob(&mut bytes, proof.trace())?;
    proof::blob(&mut bytes, &proof.goals()?)?;
    proof::blob(&mut bytes, &proof.affine()?)?;
    proof.debit(bytes.len())?;
    Ok(Evidence { cost, proof, bytes })
}
pub fn verify(source: &str, policy: &str, cert: &[u8]) -> Check<()> {
    need(cert.len() <= 33_554_432, "E_SIZE")?;
    let fresh = compile(source, policy)?;
    need(cert == fresh.bytes(), "E_EVIDENCE")
}
pub mod audit;
pub mod induction;
pub mod platform;
pub mod privacy;
pub mod reservation;
pub mod structural;
