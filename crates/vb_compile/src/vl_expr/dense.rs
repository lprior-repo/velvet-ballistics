//! Dense, pure scoring functions. Expansion never grants execution authority.
use super::{Expr, Ty, check, check_output, parse, scoring};
use crate::lattice::Constraint;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

mod pipe;
#[cfg(test)]
mod tests;

type Checked<T> = Result<T, &'static str>;
type Env = BTreeMap<String, Ty>;
const HEADER: &str = "fn review(in:Batch)->Decision[5s,65536]{\n";
const ARMS: &str = "{True->\"ship\",False->\"hold\"}";
const START: &str = "wf v=1 name=review to=5s max_bytes=65536 root=main
graph main input=batch result=decision start=score
";

struct Frame {
    env: Env,
    flow: String,
}

/// Emit the pure B2 graph and check scope, type and refinement obligations.
///
/// # Errors
/// This entry accepts only the bounded Batch -> Decision profile. It rejects
/// malformed or oversized functions and any unproved expression or binding.
pub fn expand_score(source: &str) -> Checked<String> {
    if source.len() > 16384 || source.contains(['\r', '\t']) {
        return Err("E_SIZE");
    }
    let body = source
        .strip_prefix(HEADER)
        .and_then(|s| s.strip_suffix("\n}\n"));
    let (lets, case) = body.ok_or("E_PROFILE")?.rsplit_once('\n').ok_or("E_CASE")?;
    let mut frame = Frame {
        env: scoring::inputs(),
        flow: START.to_owned(),
    };
    let count = lets.split('\n').count();
    if !(1..=32).contains(&count) {
        return Err("E_LIMIT");
    }
    for (i, line) in lets.split('\n').enumerate() {
        let next = i.checked_add(1).ok_or("E_LIMIT")?;
        frame.binding(line, &site(i, count), &site(next, count))?;
    }
    frame.decision(case)?;
    Ok(frame.flow)
}

/// Check the pinned scoring policy. A well-typed change is still a policy change.
///
/// # Errors
/// Reject any source or generated graph differing from the reviewed pair.
pub fn prove_score(source: &str) -> Checked<Ty> {
    let graph = expand_score(source)?;
    if source != include_str!("dense/score.vl") || graph != include_str!("dense/score.flow") {
        return Err("E_POLICY");
    }
    scoring::check_scoring(&graph)
}

fn site(index: usize, count: usize) -> String {
    if index == count {
        return "decide".to_owned();
    }
    if index == 0 {
        "score".to_owned()
    } else {
        format!("s{index}")
    }
}

fn slot(name: &str, env: &Env) -> Checked<String> {
    let key = format!("v.{name}");
    if !name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        || name.len() > 64
        || name.ends_with("__")
        || !name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        || matches!(
            name,
            "true" | "false" | "null" | "unit" | "let" | "case" | "fn" | "label"
        )
        || parse::reserved(name)
        || env.contains_key(&key)
    {
        return Err("E_BINDING");
    }
    Ok(key)
}

impl Frame {
    fn binding(&mut self, line: &str, site: &str, next: &str) -> Checked<()> {
        let decl = line.strip_prefix("  let ").ok_or("E_LET")?;
        let (name, rhs) = decl.split_once(":(").ok_or("E_LET")?;
        let (domain, value) = rhs.split_once(")=").ok_or("E_LET")?;
        let key = slot(name, &self.env)?;
        let (expr, uses) = self.expression(value)?;
        let grant = Constraint::integer(0, 10000);
        let ty = check_output(&expr, &self.env, &grant, domain)?;
        let mut header = format!("node {site} kind=pass uses=[{uses}] ");
        writeln!(header, "sets=[{name}:({domain})]").map_err(|_| "E_WRITE")?;
        self.flow.push_str(&header);
        writeln!(self.flow, "  pass set=[{name}={expr}] next={next}").map_err(|_| "E_WRITE")?;
        if self.env.insert(key, ty).is_some() {
            return Err("E_BINDING");
        }
        Ok(())
    }

    fn decision(&mut self, line: &str) -> Checked<()> {
        let guard = line
            .strip_prefix("  case ")
            .and_then(|s| s.strip_suffix(ARMS));
        let (expr, uses) = self.expression(guard.ok_or("E_CASE")?)?;
        if check(&expr, &self.env)? != Ty::Bool {
            return Err("E_TYPE");
        }
        write!(self.flow, "node decide kind=choice uses=[{uses}] ").map_err(|_| "E_WRITE")?;
        self.flow.push_str("sets=[label:(\"hold\"|\"ship\")]\n");
        write!(self.flow, "  when cond=({expr})").map_err(|_| "E_WRITE")?;
        self.flow.push_str(" set=[label=\"ship\"] next=finish\n");
        self.flow
            .push_str("  else set=[label=\"hold\"] next=finish\n");
        self.flow
            .push_str("node finish kind=succeed uses=[label] sets=[]\n");
        self.flow.push_str("  succeed out=v.label\n");
        Ok(())
    }

    fn expression(&self, raw: &str) -> Checked<(String, String)> {
        let text = pipe::normalize(raw)?;
        let mut expr = String::new();
        let mut field = false;
        for token in parse::lex::tokens(&text)? {
            if !field && token == "v" {
                return Err("E_BINDING");
            }
            if !field && self.env.contains_key(&format!("v.{token}")) {
                expr.push_str("v.");
            }
            expr.push_str(token);
            field = token == ".";
        }
        if expr.len() > 4096 {
            return Err("E_SIZE");
        }
        let uses = read_set(&parse::parse(&expr)?)?;
        Ok((expr, uses))
    }
}

fn read_set(expr: &Expr) -> Checked<String> {
    let mut refs = BTreeSet::new();
    let mut todo = vec![expr];
    while let Some(node) = todo.pop() {
        match node {
            Expr::Path(p) if p.starts_with("in.") || p.starts_with("v.") => {
                refs.insert(if p == "in.limit" {
                    "in.limit:(int&>=0&<=100)"
                } else {
                    p.strip_prefix("v.").unwrap_or(p)
                });
            }
            Expr::Call(_, args) | Expr::List(args) => todo.extend(args),
            _ => {}
        }
    }
    if refs.len() > 64 {
        return Err("E_LIMIT");
    }
    Ok(refs.into_iter().collect::<Vec<_>>().join(","))
}
