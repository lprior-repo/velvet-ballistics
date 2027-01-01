//! Standalone expanded B2 admission preflight. Validates graph ownership,
//! lexical bindings and effect shape. A pass grants no execution authority.
use crate::{Check, need, split};
use std::collections::{BTreeMap, BTreeSet};
use std::{iter::Peekable, str::Lines};

mod action;
mod compact;
mod fields;
mod graph;
#[cfg(test)]
mod tests;
pub(crate) use compact::dense;
use fields::{bracket, contracts, fields, id, named, parens, reads, seconds, tokens, unsigned};

const BAD: &str = "E_SYNTAX";
type Reader<'a> = Peekable<Lines<'a>>;
type Names = BTreeSet<String>;

struct Node<'a> {
    kind: &'a str,
    reads: Names,
    uses: Names,
    sets: Names,
    links: Vec<(&'a str, bool)>,
    children: Vec<&'a str>,
    updated: bool,
}

fn line<'a>(input: &mut Reader<'a>) -> Check<&'a str> {
    input.next().and_then(|s| s.strip_prefix("  ")).ok_or(BAD)
}

impl<'a> Node<'a> {
    fn expr(&mut self, raw: &str) -> Check<()> {
        self.reads.extend(reads(raw)?);
        need(self.reads.len() <= 64, "E_USES")
    }

    fn updates(&mut self, raw: &str) -> Check<()> {
        let mut seen = Names::new();
        for b in bracket(raw)? {
            let (key, value) = b.split_once('=').ok_or(BAD)?;
            id(key)?;
            need(seen.last().is_none_or(|k| k.as_str() < key), "E_ORDER")?;
            seen.insert(key.to_owned());
            self.expr(value)?;
        }
        self.updated = true;
        need(seen == self.sets, "E_SETS")
    }

    fn route(&mut self, raw: &'a str, op: &str) -> Check<()> {
        let parts = tokens(raw, op)?;
        let mut tail = parts.as_slice();
        if op == "when" {
            let (cond, rest) = tail.split_first().ok_or(BAD)?;
            self.expr(parens(named(cond, "cond")?)?)?;
            tail = rest;
        }
        let (set, rest) = tail.split_first().ok_or(BAD)?;
        self.updates(named(set, "set")?)?;
        match rest {
            [next] if next.starts_with("next=") => {
                self.links.push((id(named(next, "next")?)?, false))
            }
            [out] => self.expr(named(out, "succeed")?)?,
            [err, cause] => {
                self.expr(named(err, "fail")?)?;
                self.expr(named(cause, "cause")?)?;
            }
            _ => return Err(BAD),
        }
        Ok(())
    }

    fn simple(&mut self, input: &mut Reader<'a>) -> Check<()> {
        let raw = line(input)?;
        match self.kind {
            "pass" => self.route(raw, "pass"),
            "succeed" => self.expr(fields(raw, "succeed", ["out"])?.first().ok_or(BAD)?),
            "fail" => {
                let [code, cause] = fields(raw, "fail", ["err", "cause"])?;
                self.expr(code)?;
                self.expr(cause)
            }
            "wait" => {
                let [time, to] = fields(raw, "wait", ["", "next"])?;
                let (mode, value) = time.split_once('=').ok_or(BAD)?;
                need(matches!(mode, "dur" | "until"), BAD)?;
                self.expr(value)?;
                self.links.push((id(to)?, false));
                Ok(())
            }
            "choice" => {
                self.route(raw, "when")?;
                for _ in 1..64 {
                    if !input.peek().is_some_and(|s| s.starts_with("  when ")) {
                        break;
                    }
                    self.route(line(input)?, "when")?;
                }
                self.route(line(input)?, "else")
            }
            "report_fail" => self.adapter(raw, "report"),
            _ => Err(BAD),
        }
    }

    fn parse(input: &mut Reader<'a>) -> Check<(&'a str, Self)> {
        let [name, kind, uses, sets] = fields(
            input.next().ok_or(BAD)?,
            "node",
            ["", "kind", "uses", "sets"],
        )?;
        let mut n = Self {
            kind,
            reads: Names::new(),
            uses: contracts(uses)?,
            sets: contracts(sets)?,
            links: vec![],
            children: vec![],
            updated: false,
        };
        match kind {
            "map" | "task" | "http" | "parallel" | "loop" | "observe" => n.action(input)?,
            _ => n.simple(input)?,
        }
        need(n.uses == n.reads, "E_USES")?;
        need(n.updated || n.sets.is_empty(), "E_SETS")?;
        Ok((id(name)?, n))
    }
}

/// Audit one canonical expanded workflow, including every alternative edge.
///
/// # Errors
/// Returns a structural diagnostic if any grammar, graph or local policy
/// requirement fails. The caller must reject non-UTF-8 input before parsing.
pub fn check(source: &str) -> Check<()> {
    need(
        source.len() <= 1048576 && source.lines().all(|s| s.len() < 16384),
        "E_SIZE",
    )?;
    need(
        source.ends_with('\n') && source.chars().all(|c| !c.is_control() || c == '\n'),
        BAD,
    )?;
    let mut lines = source.lines().peekable();
    let [v, n, t, m, root] = fields(
        lines.next().ok_or(BAD)?,
        "wf",
        ["v", "name", "to", "max_bytes", "root"],
    )?;
    need(v == "1", BAD)?;
    id(n)?;
    seconds(t)?;
    unsigned(m, 1)?;
    id(root)?;
    let mut last = "";
    for _ in 0..256 {
        if !lines.peek().is_some_and(|l| l.starts_with("const ")) {
            break;
        }
        let binding = lines
            .next()
            .and_then(|l| l.strip_prefix("const "))
            .ok_or(BAD)?;
        let (key, value) = binding.split_once('=').ok_or(BAD)?;
        need(id(key)? > last, "E_ORDER")?;
        last = key;
        reads(value)?;
    }
    let mut tree = BTreeMap::new();
    let mut count = 0usize;
    for _ in 0..256 {
        if lines.peek().is_none() {
            break;
        }
        let (name, refs) = graph::read(&mut lines, &mut count)?;
        need(tree.insert(name, refs).is_none(), "E_DUPLICATE")?;
    }
    need(lines.next().is_none() && !tree.is_empty(), BAD)?;
    graph::order(root, &tree)?;
    let mut owners = BTreeSet::new();
    need(
        tree.values().flatten().all(|g| owners.insert(*g)),
        "E_OWNER",
    )
}
